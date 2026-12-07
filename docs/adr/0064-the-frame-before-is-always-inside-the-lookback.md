---
status: superseded by [ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The frame before is always inside the lookback

[ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md) replaces this decision: the
frame before the oldest frame within 66 ms is always compared, which covers the frame before.

## Context and Problem Statement

[ADR 0043](0043-a-transition-reaches-the-critical-difference-within-66-ms.md) finds a transition
where the luminance of a pixel reaches a new extreme that differs from an earlier sample by the
critical difference, and that earlier sample is at most 66 ms old. Frames are more than 66 ms apart
below 15.15 frames per second. Read to the letter, a video at 15, 12.5 or 10 frames per second
then has no earlier sample to compare with, and no transition, even when it alternates between
black and white in every frame. A video with variable frame timing has the same gap wherever two
frames are far apart, for example at a cut after a still picture. Which earlier samples does the
lookback hold when the frame before is older than 66 ms?

## Decision Drivers

* A video that flashes more than three times a second must not pass because of its frame rate.
* The 66 ms limit exists to keep slow changes over several frames from counting.
* No source answers: every Trace definition is at 30 frames per second, and no standard names a
  lowest frame rate.
* The [four-step procedure](0015-four-step-procedure-for-interpretations.md) applies the stricter
  reading where no source answers.

## Considered Options

* The frame before is always compared
* Only samples within 66 ms, as written
* No verdict for a video with frames more than 66 ms apart
* A lookback of 66 ms or two frames, whichever is longer

## Decision Outcome

Chosen option: "The frame before is always compared", because a screen shows a frame until the
next one replaces it, so the change between two consecutive frames happens in one step however
long the first one was shown. That is the fast change the standards mean, and the opposite of the
slow change the 66 ms limit leaves out. It is also the stricter reading.

* The lookback of a frame holds every earlier frame at most 66 ms old, and the frame before in
  any case. No frame older than the frame before is added: at 10 frames per second a rise that
  takes two frames, 200 ms, is no transition.
* At a constant 15.15 frames per second or more, nothing changes, because the frame before is
  inside the 66 ms anyway.
* A verdict lists the interpretation `consecutive-frames-are-always-compared` only when two
  consecutive frames of the video were more than 66 ms apart.

### Consequences

* Good, because a slide show or an animation at a low frame rate is checked like any other video.
* Good, because a cut after a long still frame counts as the one transition it is.
* Bad, because the rule has two parts, a time and "or the frame before".
* Neutral, because a decoder that drops frames makes the gap, and with it this rule, apply to
  content that was made at a higher frame rate.

### Confirmation

`crates/seizurecheck-core/tests/flash/frame_rates.rs` has
`below_15_frames_per_second_a_change_between_two_frames_still_counts` and
`below_15_frames_per_second_a_rise_over_two_frames_does_not_count`.
`crates/seizurecheck-core/tests/flash/analyzer.rs` has
`frames_further_apart_than_the_lookback_are_named_in_the_interpretations` and
`a_change_after_a_pause_longer_than_the_counting_window_still_counts`.

## Pros and Cons of the Options

### The frame before is always compared

The lookback is the frames of the last 66 ms plus the frame before.

* Good, because every frame rate gets transitions.
* Good, because it changes nothing at the frame rates Trace's media and broadcast use.
* Bad, because it is not in any standard's text.

### Only samples within 66 ms, as written

A frame with no earlier frame within 66 ms has no transition.

* Good, because it is the rule of ADR 0043 with nothing added.
* Bad, because every video below 15.15 frames per second passes every flash rule.

### No verdict for a video with frames more than 66 ms apart

The analysis would refuse the video with an error.

* Good, because seizurecheck would claim nothing about content the rule was not written for.
* Bad, because animated images and slide shows are content people need to check, and a single
  long gap in a video with variable frame timing would refuse the whole file.

### A lookback of 66 ms or two frames, whichever is longer

The lookback would grow with the frame duration.

* Good, because a change over two frames would count at low frame rates as it does at 60 frames
  per second.
* Bad, because at 10 frames per second a rise over 200 ms would count, three times the limit the
  Trace proposal states.
