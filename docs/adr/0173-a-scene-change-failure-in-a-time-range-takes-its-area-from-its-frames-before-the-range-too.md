---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A scene-change failure in a time range takes its area from its frames before the range too

## Context and Problem Statement

A failure for scene changes under the NHK/JBA guideline gives the most pixels that took part in one
scene change of its span ([ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)).
A time range reports a failure that began before it from the range's first frame
([ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)), and only the
frames of the range added to the failure. When the scene changes that break the limit lie before
the range, the frames of the range hold none, and the report said "Largest scene change: 0% of the
frame" against the limit of 80%
([issue 76](https://github.com/martinfrancois/seizurecheck/issues/76)). The count was right and the
verdict too; the area contradicted them. Which scene changes does a failure in a range take its
area from?

## Decision Drivers

* The area of a failure is the largest scene change that takes part in it, never less than the
  80% a scene change needs.
* The analysis of the whole file gives the same result as today, so no analysis version and no
  pinned digest moves.
* A range still gives what a video of only the frames it read gives
  ([ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)), and a failure
  cut at the range's start that began less than 3 s before the range is never larger than the
  whole file's.

## Considered Options

* The largest scene change of the failure's frames, those before the range included
* The largest scene change in the counting window
* A note in the report that the scene changes lie before the range

## Decision Outcome

Chosen option: "The largest scene change of the failure's frames, those before the range
included", because it is the number the whole file gives for the same failure whenever the
failure began less than 3 s before the range, and it changes nothing for the whole file.

* The analysis keeps, for each rule set with a rule for scene changes, the most pixels of one
  scene change since the count last went over the limit, for every frame it reads, also for the
  frames of the margin before a range that it does not report. Each frame over the limit carries
  that number as its area.
* In the whole file a failure starts at a scene change, so this number is the one the failure had
  before. In a range, the failure's first reported frame carries the largest scene change of the
  failure's frames in the margin.
* The margin before a range is longer than the counting window. When the range's frames hold no
  scene change, every scene change the first window of the range counts lies in the margin, and
  the count stays over the limit from the newest of them to the range, so that scene change is
  one of the failure's frames: the area is at least 80%.

### Consequences

* Good, because a failure in a range now reports a scene change of at least 80% of the frame.
* Good, because the whole file's results, the Trace Center digests and the analysis versions stay
  as they are.
* Bad, because a failure that began more than 3 s before the range can report a different area
  from the whole file's. The range's count is the whole file's only from two counting windows and
  the lookback after the margin's start
  ([ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)). That is 3 s
  before the range when NHK/JBA is checked alone, and further back with more rule sets. A failure
  that began before the margin reports the largest scene change of the part the range read, which
  can be smaller. In the margin's first 2.066 s the range can count a run that the whole file
  continues. A failure that began there can then go over the limit earlier in the range than in
  the whole file and take in a larger scene change from those frames. Both cases need scene
  changes over the limit for more than 3 s.

### Confirmation

`a_range_that_starts_inside_a_scene_change_failure_reports_its_scene_changes` in
`crates/seizurecheck-core/tests/flash/time_range.rs` checks the area of a failure in a range against
the whole video's, and
`a_scene_change_failure_that_starts_before_the_range_keeps_the_area_of_its_scene_changes` in
`crates/seizurecheck-cli/tests/time_range.rs` reads it in the summary, the JSON and the HTML report.
The digest test `crates/seizurecheck-core/tests/flash/result_digest.rs` shows that the whole file's
results did not move.

## Pros and Cons of the Options

### The largest scene change of the failure's frames, those before the range included

The area of each frame over the limit is the largest scene change since the count went over the
limit, counted over every frame read, and a failure takes the largest area of its frames as
before.

* Good, because the whole file gives what it gave, frame for frame.
* Good, because the time-range tests' rule that a cut failure is never larger than the whole
  file's still holds for a failure that began less than 3 s before the range.
* Bad, because the analysis keeps one more number per rule set with a rule for scene changes.

### The largest scene change in the counting window

The area of each frame over the limit is the largest scene change among those the counting window
holds at that frame, the option the issue named first.

* Good, because it names the scene changes the count is made of.
* Bad, because a window can hold scene changes from before the count went over the limit, so the
  whole file's failures would report larger areas than today. That moves the NHK/JBA results on
  the Trace Center's scene set, its digest and its analysis version, for a reading no source asks
  for.
* Bad, because a failure in a range could then be larger than the same failure of the whole
  file.

### A note in the report that the scene changes lie before the range

The area stays 0%, and the summary, the JSON and the HTML say that the failure's scene changes
lie before the range.

* Good, because the analysis stays as it is.
* Bad, because the report would still give a number below the 80% every scene change has, and
  each output would need its own text to explain it.
