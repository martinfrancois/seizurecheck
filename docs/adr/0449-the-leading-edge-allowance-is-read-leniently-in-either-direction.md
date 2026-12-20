---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, following martinfrancois's comment of 2026-12-03 on issue 418 for the Ofcom half and his rule to pick the conservative option and record it when a choice is his"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The leading-edge allowance is read leniently in either direction

## Context and Problem Statement

ITU-R BT.1702-3, Annex 1, Guideline 1, fails more than three flashes in any one second and
accepts, as a clarification, successive flashes whose leading edges are at least 360 ms apart in
a 50 Hz environment or 334 ms in a 60 Hz one. Ofcom's Guidance Notes, Section 2, Annex 1,
paragraph 3.1.1, accept flashes whose leading edges are 9 frames or more apart.
[ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) gave the allowance
no test of its own, on the grounds that such flashes never exceed the count, and read Ofcom's 9
frames as 360 ms.

[Issue 418](https://github.com/martinfrancois/seizurecheck/issues/418) shows that the grounds hold
only when both directions of change are paced. With rises 360 ms apart and one fall early, seven
changes fit in 960 ms: the count fails the video, while a reader who takes the rises as the
leading edges accepts it. Under ITU-R the failure named no reading it rested on and the verdict
under the lenient readings stayed a fail. Under Ofcom the failure rested on
`nine-frames-are-360-ms`, which at 25 frames per second decides nothing, because its check
accepted a pixel paced in either direction.

How is the allowance read, and how does a failure say what it rests on?

## Decision Drivers

* The stricter verdict stays the default, as the issue and martinfrancois's comment ask.
* A failure names each reading that would remove it alone
  ([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)).
* A time is compared as a time: the count compares times exactly, at any frame rate and at
  frame times that vary.
* Ofcom's 9 frames against 360 ms stays its own interpretation, and at 25 frames per second no
  failure rests on it (martinfrancois's comment of 2026-12-03).
* The feature film of the performance baseline stays within its time.

## Considered Options

* Evaluate either direction at the rule set's time, measured on the frames' times
* Keep the allowance without a test and correct the sentences only
* Evaluate either direction at a number of frames worked out once per video

## Decision Outcome

Chosen option: "Evaluate either direction at the rule set's time, measured on the frames' times",
because it is the only one that lets a failure say it rests on the allowance at every frame rate,
including files whose frame times vary.

The rule:

* The applied reading stays: the allowance applies only when the rises and the falls are both far
  enough apart, which follows from the count, so a pixel fails on its count alone.
* `pacing-follows-from-the-count` under ITU-R gets an evaluated lenient reading: a pixel over the
  count is acceptable when its successive runs in one direction, rises or falls, are each at
  least 334 ms apart within the counting window. 334 ms is the shorter of the guideline's two
  times, so it is the most lenient reading at any frame rate.
* Ofcom gets its own interpretation, `ofcom-pacing-follows-from-the-count`, with the same
  reading at 360 ms, its 9 frames at 25 frames per second.
* Two runs in one direction are close when the newer one starts less than that time after the
  older one, measured on the frames' times as the clock gives them. 334 ms and 360 ms apart are
  far enough. Each counting stage that keeps the leading edges holds, for each recent frame, the
  oldest frame less than that time before it.
* `nine-frames-are-360-ms` keeps its applied reading. Its lenient reading, 9 frames of the video
  with both directions paced, is no longer evaluated: it needs a second count of the leading
  edges. Its class becomes "not evaluated: needs a second count".
* Both times are at least a third of the counting window, so four runs of one direction within a
  counting window always hold a close pair. The rings rely on that, and setting up a stage with a
  shorter time panics.
* A counting stage keeps the leading edges at one time. On content where ITU-R and Ofcom detect
  together, sRGB and HDR content, they now count apart. On SDR video they already measured with
  different displays and count apart as before.
* The results of ITU-R and Ofcom can change, so each analysis version goes up to 4
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

This narrows ADR 0157, whose sentence that the pacing allowances follow from the count now holds
only when both edges are paced, and the table of ADR 0165.

### Consequences

* Good, because a failure that a reader of the text could pass says so: the clip of the issue
  fails ITU-R and Ofcom, rests on the pacing reading of each, and passes under the lenient
  readings.
* Good, because the time is exact. At 50 frames per second 17 frames, 340 ms, pass ITU-R's
  reading and fail Ofcom's, and on a file with a 1 ms time base whose frames come 33 or 34 ms
  apart each pair is judged on its own times.
* Bad, because at 30 frames per second a failure of flashes whose rises and falls are both 9
  frames, 300 ms, apart no longer rests on `nine-frames-are-360-ms`. The failure stays, and its
  report names that interpretation among those not evaluated. Five of the eight broadcast
  dispositions of Trace's lists have such an Ofcom failure, four of them a luminance failure whose
  listed pass that reading explained. martinfrancois can ask for the second count, which would
  bring it back.
* Bad, because on sRGB and HDR content with both rule sets the analysis keeps two more counting
  stages for luminance transitions and one more for red: six and ten in place of four and nine
  with the five rule sets without a tier.
* Bad, because ITU-R's counting stages now keep the leading edges, so a frame where ITU-R is over
  its count also works out which pixels are paced, as Ofcom's did.
* Neutral, because each stage that keeps the leading edges holds one frame number per recent
  frame, about a second and a half of frames.

### Confirmation

`crates/seizurecheck-core/tests/flash/lenient_readings.rs`:
`itu_r_fails_rises_360_ms_apart_with_close_falls_resting_on_the_pacing_reading` holds the clips
of the issue at 25, 30 and 50 frames per second,
`ofcom_fails_rises_360_ms_apart_with_close_falls_resting_on_its_pacing_reading` the clip of
martinfrancois's comment, and `flashes_with_both_edges_9_frames_apart_pass_at_25_frames_per_second`
the controls. `leading_edges_in_one_direction_334_ms_apart_pass_the_lenient_reading_of_itu_r`,
`leading_edges_in_one_direction_360_ms_apart_pass_the_lenient_reading_of_ofcom` and
`leading_edges_exactly_334_ms_and_360_ms_apart_are_far_enough` hold the times at nine frame rates
and at their edges, `at_variable_frame_times_the_leading_edges_are_measured_on_their_times` on
times that vary, and `ofcoms_nine_frames_read_as_frames_of_the_video_are_not_evaluated` the new
class. `crates/seizurecheck-core/tests/flash/pacing.rs` keeps every result.

## Pros and Cons of the Options

### Evaluate either direction at the rule set's time, measured on the frames' times

Each rule set's counting stage keeps the leading edges closer than its own time, worked out per
frame from the frames' times.

* Good, because the failure of the issue rests on the reading that removes it.
* Good, because the time holds at any frame rate and on frame times that vary.
* Bad, because ITU-R and Ofcom no longer share a counting stage on sRGB and HDR content.
* Bad, because Ofcom's 9 frames of the video are no longer evaluated.

### Keep the allowance without a test and correct the sentences only

The documents stop saying that such flashes never exceed the count, and the code stays.

* Good, because nothing in the analysis changes.
* Bad, because a failure a reader of the text could pass still says it remains under every
  lenient reading, against ADR 0165.

### Evaluate either direction at a number of frames worked out once per video

The time becomes a number of frames from the video's nominal frame rate, as Ofcom's 9 frames were
counted before.

* Good, because the rings already counted leading edges in frames.
* Bad, because a file whose frame times vary has no one number of frames. Files with a 1 ms time
  base at 29.97, 30, 23.976 and 59.94 frames per second have frames 1 ms either side of the
  nominal time, so the number of frames is right for some pairs and wrong for others.

## More Information

The issue's own evidence and the comment's command-line runs are in
[issue 418](https://github.com/martinfrancois/seizurecheck/issues/418). Every test the
Confirmation names, but the controls and `pacing.rs`, failed on the branch base, 547f51b5 of
`integrate/0.4.0`.

Whether Harding FPA applies the allowance to unevenly paced flashes is not known; a run of it on
the 25 frames per second clip of the issue would tell. Look at this record again when such a run
is available, or when the second count for Ofcom's 9 frames comes.
