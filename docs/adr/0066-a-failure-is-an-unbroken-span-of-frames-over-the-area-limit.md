---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A failure is an unbroken span of frames over the area limit

Narrowed by [ADR 0532](0532-a-failure-reports-its-highest-count.md): `transitions` is the highest
count while the failure lasted, not the limit plus one.

## Context and Problem Statement

The analysis model says a failure carries its clause, kind, start, end, count and area. A rule set
fails at a frame when the flash area at that frame is larger than its area limit, and that is true
frame after frame while the flashing goes on. The model does not say how those frames become
failures, and it does not say which count a failure reports when the counting stage keeps only as
many runs per pixel as the verdict needs. What is one failure, and which numbers does it hold?

## Decision Drivers

* A report must say where and when, in few enough entries to read.
* The numbers must be exact and the same on every platform.
* Counting keeps seven runs per pixel
  ([ADR 0065](0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md)), so a count above
  seven is not known.

## Considered Options

* One failure per unbroken span of frames over the area limit
* One failure per frame
* One failure per rule and video
* A span that starts at the first transition of the second that broke the limit

## Decision Outcome

Chosen option: "One failure per unbroken span of frames over the area limit", because it gives
one entry per stretch of flashing with exact frame positions, and needs no number the counting
stage does not have.

* `start` is the first frame at which the flash area is larger than the area limit. `end` is the
  last frame of the unbroken span. Both hold the frame's position from 0 and its timestamp.
* `transitions` is the transition limit plus one, 7 for the three rule sets of today: every pixel
  of the flash area saw at least that many within one second. It is not the highest count.
* `area_pixels` is the largest flash area of any frame of the span. `region_pixels` is the pixel
  count of the whole frame, so a report can print the share.
* `bounds` is the smallest rectangle around the flash area of every frame of the span.
* A failure that is open at the last frame ends there.

### Consequences

* Good, because a video that flashes for ten seconds has one failure, not 300.
* Good, because flashing that stops and starts again later gives two failures.
* Bad, because the transitions that broke the limit began up to one second before `start`. A
  report that shows the passage must start one second earlier.
* Bad, because `transitions` does not say how far above the limit the video is.
* Neutral, because a failure goes on after the flashing stops, until fewer than seven runs of the
  pixels are inside the last second.

### Confirmation

`crates/seizurecheck-core/tests/flash/analyzer.rs` has `a_failure_says_when_where_and_how_much`,
`flashing_that_stops_and_starts_again_is_two_failures` and
`a_failure_that_lasts_to_the_end_of_the_video_is_reported`.

## Pros and Cons of the Options

### One failure per unbroken span of frames over the area limit

A failure opens at the first frame over the limit and closes at the first frame that is not.

* Good, because it needs one open failure per rule set as state.
* Bad, because of the one-second offset between the cause and `start`.

### One failure per frame

Every frame over the limit is a failure of its own.

* Good, because each entry has the exact area of its frame.
* Bad, because a report would have to merge the entries again to be readable.

### One failure per rule and video

The first frame over the limit is reported, and nothing after it.

* Good, because the verdict needs no more.
* Bad, because a user who fixes the first passage learns about the second only on the next run.

### A span that starts at the first transition of the second that broke the limit

`start` would be the frame of the oldest of the seven runs.

* Good, because the span would cover the flashing a viewer sees.
* Bad, because the pixels of a flash area need not share their oldest run, so the start would
  need a rule of its own, such as the earliest run of any pixel, and a pass over all pixels at
  every failure.
