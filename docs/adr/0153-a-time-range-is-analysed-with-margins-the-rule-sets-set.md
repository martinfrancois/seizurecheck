---
status: superseded by [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A time range is analysed with margins the rule sets set

[ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) replaces this decision: it
keeps the meaning of a time range and widens the margin before it by one counting window.

## Context and Problem Statement

[Issue 40](https://github.com/martinfrancois/seizurecheck/issues/40) asks for an analysis of a part of a
file: the real-footage check spent 595 s on the whole of Tears of Steel for 2.5 s of flashing.
martinfrancois asked to cut long clips to the part that flashes, "a little bit before and after",
because that "has the same effect". A frame's result depends on frames before it: a count of
transitions looks back over a counting window of one second, each transition looks back over the
lookback of 66 ms, ISO 9241-391 and the Trace Center proposal merge transitions closer than their
merge interval, and the Trace proposal decides a frame only once the frames 20 ms after it are
known. A pattern counts once it has been on screen for 0.5 s, and its motion is judged over the
frames of the 0.5 s before.
What does the analysis of a range mean, how much of the file does it read around the range, and how
does it report what crosses the range's edges?

## Decision Drivers

* A range's result has a meaning that holds by construction, not one that depends on what the
  analysis does today.
* A range finds what the analysis of the whole file finds inside it wherever the analysis allows,
  and where it can't, the outputs say so.
* The span read around a range comes from the rule sets' own data. A rule set that looks back
  further widens it with no other change.
* Times are exact fractions, so a range gives the same frames on every platform.
* Decoding runs at several hundred frames per second and the analysis at about ten, so reading a
  frame to skip it costs little.

## Considered Options

* Margins summed from each rule set's intervals, findings cut at the range
* One fixed margin for every rule set
* Analyse the whole file and report only the range

## Decision Outcome

Chosen option: "Margins summed from each rule set's intervals, findings cut at the range", because
it is the smallest span that fills every window ending in the range, and it follows the rule sets
when they change.

* An analysis of a range gives exactly the result an analysis of a video gives when that video
  holds only the frames the range read: from the frame on screen when the margin before begins to
  the end of the margin after the range. Its frames and times are then counted in the whole file.
  This is what martinfrancois asked for in his own words, the clip cut to the part that flashes with
  a little before and after, and it is true by construction, because the analysis sees nothing
  else.
* The whole file can give another result for the same span. The analysis remembers the direction
  of each pixel's last change, brighter or darker, without a time limit, so a change can continue
  a run that began minutes earlier. A range starts with no direction, so it can count a run there
  that the whole file does not. The test `a_range_counts_a_run_that_the_whole_video_continues`
  shows a range that fails where the whole video passes. The margin before is the widest any
  checked rule set needs, so the frames read, and with them a rule set's verdict on the range, can
  change when another rule set is checked with it.

* A time range holds the frames whose time, counted from the first frame of the file, is at least
  `from` and at most `to`. A frame belongs to a range by the time it starts, the time a report
  gives it, so a frame that starts just before `from` is outside the range though it is still on
  screen at `from`. A range without `to` runs to the end of the file. A range that ends where it
  starts, or before, is refused.
* The margin before is, for each rule set, the counting window, plus the lookback, the merge
  interval and the synchrony interval that the transitions at the start of that window looked
  back over in turn, plus, for a rule set with a relaxed tier, the longest the tier allows
  flashing and one more counting window, which is how long flashing can take to reach the tier.
  For a rule set with a pattern rule it is at least the time on screen plus the 0.5 s window of
  the pattern's motion, 1 s today, which no rule set's flash margin is shorter than.
  The analysis takes the largest of these. For the rule sets of today that is 1.066 s for
  ITU-R BT.1702-3, Ofcom and WCAG 2.3.1, 1.066 s plus 1/65 s for ISO 9241-391, 1.101 s for the
  Trace Center proposal and 4.066 s for NHK/JBA.
* The margin after is the largest synchrony interval: 20 ms with the Trace Center proposal, else
  none. Nothing else waits for later frames.
* `Margins::for_rule_sets` in `crates/seizurecheck-core/src/time_range.rs` computes both margins. A
  rule set or warning that looks back further, such as the five seconds of the extended-flashing
  warning of [ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)
  once it exists, adds its interval there.
* The analysis starts with the frame on screen when the margin before begins: a frame is skipped
  when the next frame is shown by then. It reads every frame up to `to` plus the margin after and
  ends at the first frame after that. Skipped frames keep their place in the count, so frame
  numbers and times are those of the whole file.
* Only frames in the range are reported. A failure or a warning that starts in the margin before
  is reported from the range's first frame, one that goes on after the range ends at its last
  frame, and its area, bounds and counts are taken over the frames in the range. The same holds
  for a pattern failure or warning, and the onset of a pattern failure is reported no earlier
  than the range's first frame. The analysis decides whether a span of pattern frames raises a
  warning over all the frames read, as in the video that holds only them. That decision can
  depend on how long the span lasts and on a failure that follows it. A range in which no frame starts has no verdict.

### Consequences

* Good, because a range of a few seconds in a long file costs the decoding of the file up to the
  range and the analysis of the range and its margins only.
* Good, because the margins change with the rule sets.
* Bad, because a range's verdict can differ from the whole file's verdict on the same span, as
  above. In every comparison made so far the range found the same failures as the whole file or
  more, never fewer: on the generated videos of the tests, and on the real footage of
  `docs/reference-set/real-footage.md`, where two ranges found more. The reason is that a range
  starts with no direction, so it can only count a run where the whole file continues one. That
  is an observation about the analysis of today, not a promise: a change to the analysis can
  break it.
  [Issue 66](https://github.com/martinfrancois/seizurecheck/issues/66) asks whether the direction
  should expire, which would make every verdict depend on a bounded stretch of video and a range
  give exactly the whole file's result.
* Bad, because a use of the relaxed tier of NHK/JBA that goes on past the range ends at the range's
  last frame, and the range can warn about it where the whole file warns at a later frame. The
  command does not offer NHK/JBA yet
  ([ADR 0088](0088-the-command-offers-a-rule-set-once-the-report-can-show-its-results.md)).
* Bad, because a pattern that appears less than 0.5 s before the end of the frames read draws a
  short-pattern warning in the range where the whole file, which shows it for longer, fails it
  after the range.
  An uncounted pattern that appears there draws no warning in the range, where the whole file
  warns once it has lasted 0.5 s.
* Neutral, because the interpretations a rule set lists come from every frame the analysis read,
  the margins included.

### Confirmation

`crates/seizurecheck-core/tests/flash/time_range.rs`:
`a_range_of_bursts_gets_what_its_frames_get_as_a_video_of_their_own` and
`a_range_of_long_flashing_gets_what_its_frames_get_as_a_video_of_their_own` cut the frames each
range read out as a video of their own, starting at time 0, and compare the complete results:
every failure, warning, verdict, measured value and interpretation. They do this at seven frame
rates from 24 to 120 frames per second, for each rule set alone and all together, for ranges that
start and end before, inside and after each failure.
`a_range_of_a_pattern_gets_what_its_frames_get_as_a_video_of_their_own` does the same for the
pattern rules of ITU-R BT.1702-3 and ISO 9241-391 on a video of regular stripes. On the same
videos they compare each range
with the whole video, which finds the same failures there. `the_margins_come_from_the_rule_sets`
pins the margins, `the_synchrony_gate_reads_past_the_end_of_a_range` the margin after, and
`a_range_skips_the_frames_before_its_margin_and_ends_after_it` the frames read.

## Pros and Cons of the Options

### Margins summed from each rule set's intervals, findings cut at the range

The core computes each margin from the rule sets of the analysis, skips the frames before the
margin, stops after it, and reports only what lies in the range.

* Good, because it reads the least that fills every window ending in the range.
* Good, because the margins follow the rule sets' data.
* Bad, because a pixel's direction from before the margin is lost, which can add a transition.

### One fixed margin for every rule set

A constant, such as five seconds, read before every range.

* Good, because it is simple to explain.
* Bad, because it is a second copy of the rule sets' intervals that a change to a rule set can
  leave too short without any test noticing.
* Bad, because it reads more than most rule sets need.

### Analyse the whole file and report only the range

The analysis reads every frame and the report leaves out what lies outside the range.

* Good, because the findings in the range are exactly those of the whole file.
* Bad, because the result in the range then depends on every frame before it, as the whole
  file's does.
* Bad, because it saves no time, which is what [issue 40](https://github.com/martinfrancois/seizurecheck/issues/40)
  asks for.

## More Information

[ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md) gives the command's
options, and [ADR 0155](0155-the-real-footage-check-reads-time-ranges-side-by-side.md) the time
ranges of the real-footage check. Look at this record again when a rule set or warning gains an
interval that looks back or ahead.
