---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, following martinfrancois's comment of 2026-12-03 on issue 418 for the Ofcom half"]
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

* Evaluate either direction at the rule set's time, from the runs the rings hold when a frame fails
* Evaluate either direction at the rule set's time, from the close pairs kept for every pixel
* Keep the allowance without a test and correct the sentences only
* Evaluate either direction at a number of frames worked out once per video

## Decision Outcome

Chosen option: "Evaluate either direction at the rule set's time, from the runs the rings hold when
a frame fails", because it lets a failure say what it rests on at every frame rate, also where
frame times vary, and does no work on a pixel that is not over the count.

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
  far enough.
* Timestamps are rounded. In whole milliseconds, 8 frames at 24 frames per second last 333 or 334
  ms, though all last 333.33 ms. So a pair that reaches the time by less than a tick is still close
  when some other pair as many frames apart in the window lasts one tick less and every other one as
  long or one tick less. Where they differ by more, the frame times vary, or a frame is missing, and
  the times are taken as they are. The rule applies in a time base of a millisecond or finer alone,
  because in a coarser one a tick can be a whole frame.
* `nine-frames-are-360-ms` keeps its lenient reading, 9 frames of the video, and answers for the
  measure alone: it accepts a pixel whose rises and falls are both 9 frames apart. At 25 frames per
  second that is the reading applied, so no failure rests on it there. When only one direction is 9
  frames apart and that is less than 360 ms, a failure rests on neither reading of Ofcom alone and
  goes under both together.
* The results of ITU-R and Ofcom can change, so each analysis version goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

How a stage answers:

* Four runs of one direction within a second always hold two less than a third of a second apart.
  So with eight runs in the counting window both directions have a close pair. With seven, the
  direction of the newest run has one, and the three runs of the other direction decide. The rings
  hold all seven.
* A ring of seven places does not tell seven runs from eight. While a block of 64 pixels has one
  over the count, the stage notes which run each of its pixels drops. No other block is looked at.
* On rings packed into the bits of 26 frames, the stages already compared leading edges 9 frames
  apart. Where 9 frames last as long as 334 ms and 360 ms, as at 24 and 25 frames per second, that
  answer is the one asked for and is used, also in a file whose times are whole milliseconds. On
  other frame times a batch of frames ends before a count can go over the area limit, and the frame
  is judged alone.

This narrows ADR 0157, whose sentence that the pacing allowances follow from the count now holds
only when both edges are paced, and the table of ADR 0165.

### Consequences

* Good, because a failure that a reader of the text could pass says so: the clip of the issue
  fails ITU-R and Ofcom, rests on the pacing reading of each, and passes under the lenient
  readings.
* Good, because the time is exact. At 50 frames per second 17 frames, 340 ms, pass ITU-R's
  reading and fail Ofcom's, and where frame times vary each pair is judged on its own times.
* Good, because ITU-R and Ofcom keep sharing their counting stages, and an analysis of ITU-R alone
  keeps no plane of close pairs.
* Bad, because a frame over the count now takes a pass over the pixels that are over it for each of
  the two times, and ITU-R's frames take one where they took none, in a batch as well.
* Bad, because once a pixel is over the count, a stage takes 4 bytes per pixel more on frames it
  counts one at a time. The memory estimates of
  [ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) were
  measured with it.
* Bad, because a video at another rate than about 24 or 25 frames per second, such as 30, or with
  variable frame times, can lose its batches at a failure or near one. Batches need a counting window of
  at most 26 frames, or 44 at a width that is a multiple of 64 since
  [ADR 0680](0680-groups-of-frames-count-windows-of-up-to-44-frames-in-bit-slices.md), and are not formed
  above about 30 frames per second. At such a width a video does not get them back with all six rule sets,
  nor with the Ofcom rule set alone once a window had more than 26 frames. The rest of the video is then
  counted one frame at a time.
  [Issue 1084](https://github.com/martinfrancois/seizurecheck/issues/1084) and
  [issue 1106](https://github.com/martinfrancois/seizurecheck/issues/1106) have measurements for all six
  rule sets.

### Confirmation

`crates/seizurecheck-core/tests/flash/lenient_readings.rs`:
`itu_r_fails_rises_360_ms_apart_with_close_falls_resting_on_the_pacing_reading` holds the clips
of the issue at 25, 30 and 50 frames per second,
`ofcom_fails_rises_360_ms_apart_with_close_falls_resting_on_its_pacing_reading` the clip of
martinfrancois's comment, and `flashes_with_both_edges_9_frames_apart_pass_at_25_frames_per_second`
the controls. `leading_edges_in_one_direction_334_ms_apart_pass_the_lenient_reading_of_itu_r`,
`leading_edges_in_one_direction_360_ms_apart_pass_the_lenient_reading_of_ofcom` and
`leading_edges_exactly_334_ms_and_360_ms_apart_are_far_enough` hold the times at nine frame rates
and at their edges, and `at_variable_frame_times_the_leading_edges_are_measured_on_their_times`
times that vary.
`eight_frames_at_24_frames_per_second_miss_334_ms_in_whole_milliseconds`,
`two_pairs_that_reach_the_time_by_rounding_are_close` and
`rounded_times_are_taken_as_they_are_where_a_frame_is_missing` hold the rounded times, and
`batches_name_the_readings_a_failure_rests_on_as_single_frames_do` batches at 20, 24 and 25 frames
per second. `both_edges_9_frames_apart_at_30_frames_per_second_rest_on_the_360_ms_alone` and
`one_edge_9_frames_apart_at_30_frames_per_second_rests_on_two_readings_together` tell the two
readings of Ofcom apart. `leading_edges_are_judged_the_same_in_every_layout_as_from_all_the_runs`
in `flash/counting.rs` compares each layout of the rings with a count over every run.
`crates/seizurecheck-core/tests/flash/pacing.rs` keeps every result.

## Pros and Cons of the Options

### Evaluate either direction at the rule set's time, from the runs the rings hold when a frame fails

Each counting stage answers for the pixels over the count, on a failing frame, from the runs its
rings already hold.

* Good, because a video whose pixels stay below the count does no work for it.
* Good, because the time holds at any frame rate and on frame times that vary.
* Bad, because it needs the argument about seven and eight runs above, and a note of the runs that
  leave a ring.

### Evaluate either direction at the rule set's time, from the close pairs kept for every pixel

Each counting stage writes down, per pixel and direction, the newest two runs closer than its time,
as Ofcom's stages do for 9 frames.

* Good, because a failing frame reads the answer directly.
* Bad, because ITU-R's stages take 8 bytes per pixel more and update them on every run, also where
  no pixel comes near the count.
* Bad, because a stage has one time, so ITU-R and Ofcom would count apart on sRGB and HDR content,
  and 9 frames of the video would need a further count.

### Keep the allowance without a test and correct the sentences only

The documents stop saying that such flashes never exceed the count, and the code stays.

* Good, because nothing in the analysis changes.
* Bad, because a failure a reader of the text could pass still says it remains under every
  lenient reading, against ADR 0165.

### Evaluate either direction at a number of frames worked out once per video

The time becomes a number of frames from the video's nominal frame rate.

* Good, because the rings already counted leading edges in frames.
* Bad, because a file whose frame times vary has no one number of frames. Files with a 1 ms time
  base at 29.97, 30, 23.976 and 59.94 frames per second have frames 1 ms either side of the
  nominal time, so the number of frames is right for some pairs and wrong for others.

## More Information

The issue's own evidence and the comment's command-line runs are in
[issue 418](https://github.com/martinfrancois/seizurecheck/issues/418).

Neither text says which edge of a flash leads. The 334 ms are ITU-R's number for 60 Hz. At
30,000/1,001 frames per second 10 frames last 333.67 ms, so they do not reach it. The first edition
of the ITU-R text said ten frames there. A third of a second in place of 334 ms would accept them.

Whether Harding FPA applies the allowance to unevenly paced flashes is not known; a run of it on
the 25 frames per second clip of the issue would tell. Look at this record again when such a run
is available.
