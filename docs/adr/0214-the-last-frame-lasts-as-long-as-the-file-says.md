---
status: accepted
date: 2026-11-16
decision-makers: ["martinfrancois, for taking the end time the file states and the range's own end after a time range, in the brief for [issue 51](https://github.com/martinfrancois/seizurecheck/issues/51) on 2026-11-16", "implementing coding agent, for how the analysis takes them and for reading the range's own end as the end of the margin after it"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The last frame lasts as long as the file says

## Context and Problem Statement

A frame lasts until the next one begins. The last frame has no next one, so the analysis let it
last as long as the time between the last two frames: the pattern timeline
(`Timeline::end_of_newest`) and the span of extended flashing both did. A video file often states
when its last frame stops being shown, by the duration of its last packet or by a frame duration,
and `VideoFile::end` gives that end. The command used it only for the duration in the report,
because `Analyzer::finish` took no end time
([issue 51](https://github.com/martinfrancois/seizurecheck/issues/51)).

A last frame held for 2 s then counted as on screen for one frame interval, so a pattern shown
only in it passed where it should count. The other way round, a short last frame after a long one
counted as on screen as long as the long one. An animated image is analysed as a loop
([ADR 0078](0078-animated-images-are-analysed-as-loops.md)), so its held last frame lasts until
the next pass begins in every pass but the last frame the analysis reads.

How does the analysis learn when the last frame ends, and what does it do after a time range
stopped the run early?

## Decision Drivers

* A frame must count for as long as a viewer sees it.
* A library caller without an end time must keep working, with the behaviour it has today for a
  whole video.
* The analysis of a time range must stay the analysis of a video that holds only the frames it
  read, from the start of the margin before the range to the end of the margin after it, as
  `Analyzer::limit_to` promises
  ([ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md)).
* Verdicts stay integer-exact: the end is a timestamp in the frames' time base.

## Considered Options

* A second finishing call that takes the end
* `Analyzer::finish` takes an optional end
* The decoder adds a last frame at the end time
* Keep the time between the last two frames

## Decision Outcome

Chosen option: "A second finishing call that takes the end", because it gives the analysis the
end the file states without changing the callers that have none, and it keeps every frame a real
frame of the file.

* `Analyzer::finish_at(end)` ends the video at `end`. `Analyzer::finish()` keeps the time between
  the last two frames for a whole video.
* The pattern timeline and the span of extended flashing end the last frame at `end`. An `end` at
  or before the last frame's start changes nothing. An `end` in another time base than the frames
  is an error, `AnalysisError::TimeBaseChanged`.
* The command passes `VideoFile::end` when the file states one and decoding reached the end of
  the file.
* After a frame past a time range's margin stopped the run, the range's own end applies: the
  last frame read lasts until the end of the margin after the range, whichever way the analysis
  finishes, as in a video that holds only the frames read. That end is rounded up to a whole tick
  of the frames' time base, so the frame lasts at most one tick longer than the margin. A range
  that reaches past the end of the file stops nothing, and the file's end applies. The margin
  after is zero unless Trace 2024 runs, whose synchrony gate waits for later frames, so for the
  four rule sets whose verdict can move the end is the range's `to` in a run without it.
* The analysis versions of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA rise: their pattern
  rule reads the time on screen, and the first three warn of extended flashing.

### Consequences

* Good, because a pattern held in the last frame of a video file counts for as long as the file
  shows it, and a short last frame after a long one no longer counts as long.
* Good, because a caller without an end time sees no change on a whole video.
* Neutral, because a time range that a later frame stopped now ends its last frame read at the end
  of the margin after it, also for a caller of `Analyzer::finish()`, where it lasted as long as
  the time between the last two frames read.
* Bad, because the library has two ways to finish. A caller that knows the end has to call the
  second.
* Neutral, because animated images change only in their last frame read: each earlier pass
  already showed the held frame until the next pass began.

### Confirmation

* `crates/seizurecheck-core/tests/pattern/time.rs`:
  `a_pattern_in_a_last_frame_held_until_500_ms_counts_and_until_499_ms_does_not` and
  `after_a_time_range_the_last_frame_read_ends_with_the_margin_after_it`.
* `crates/seizurecheck-core/tests/flash/extended.rs`:
  `a_last_frame_held_until_five_seconds_gives_the_video_a_span_to_warn_in`.
* `crates/seizurecheck-cli/tests/findings.rs`:
  `a_pattern_in_a_last_frame_held_for_half_a_second_fails_and_one_held_shorter_passes`, whose
  stripes held 0.49 s at the end of the loop failed before this change. A looping image can't
  show the other side, a held last frame that passed before: each earlier pass already shows the
  held frame for its whole delay. The core test above shows it with the end passed directly.
* The unit tests of `Timeline` in `crates/seizurecheck-core/src/pattern/timeline.rs`.

## Pros and Cons of the Options

### A second finishing call that takes the end

`Analyzer::finish_at(end)` next to `Analyzer::finish()`, which keeps the time between the last two
frames.

* Good, because the callers without an end, the tests, the examples and the benchmark, stay as
  they are.
* Bad, because there are two calls that end an analysis.

### `Analyzer::finish` takes an optional end

`Analyzer::finish(end: Option<Timestamp>)`, called with `None` where no end is known.

* Good, because there is one call.
* Bad, because every caller changes, and `None` says less than a call without an argument.

### The decoder adds a last frame at the end time

The decoder repeats the last picture at the end time, so the frame before it ends there.

* Good, because the analysis needs no change.
* Bad, because the repeated frame is a frame the file does not have: it is counted, analysed and
  reported, and it would need the time between it and a frame after it in turn.

### Keep the time between the last two frames

The last frame lasts as long as the time between the last two frames, whatever the file says.

* Good, because nothing changes.
* Bad, because a pattern held in the last frame of a file passes where it should count, the case
  of [issue 51](https://github.com/martinfrancois/seizurecheck/issues/51).

## More Information

`docs/architecture/pattern-model.md`, section "Time on screen", and
`docs/architecture/analysis-model.md`, the section on extended flashing, describe the end of the
last frame. This record narrows
[ADR 0149](0149-extended-flashing-is-timed-on-whole-frames.md), whose last frame lasted as long
as the time between the last two.
