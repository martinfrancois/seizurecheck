---
status: superseded by [ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A transition is a new extreme that reaches the critical difference within 66 ms

[ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md) replaces this decision: it
keeps the new extreme and starts the 66 ms at the first frame that shows the change.

## Context and Problem Statement

The standards define a flash as a pair of opposing changes in luminance of a given size. None of
the broadcast standards says how fast a change must be to count, and none says how to find a
change in a sampled signal. WCAG 2.2 says a transition is the change between adjacent peaks and
valleys. The Trace 2024 proposal says a change that takes more than 66 ms to reach the critical
difference does not count. How does seizurecheck decide, per pixel and per frame, that a transition
happened?

## Decision Drivers

* Trace's lists for ITU-R, Ofcom, ISO, WCAG and its own proposal contain slow and stepped changes.
* The rule must work at any frame rate and with variable frame timing.
* A slow fade must not count, and a fast change must not count twice.
* The stricter reading applies where no source answers.

## Considered Options

* Difference between neighbouring frames
* Sum of changes between a low and a high, with no time limit
* New extreme within a 66 ms lookback

## Decision Outcome

Chosen option: "New extreme within a 66 ms lookback", because it reproduces Trace's expected
results where the unlimited sum does not, and unlike the frame difference it keeps one meaning at
every frame rate.

Frame `k` holds a rising transition when an earlier sample at most 66 ms old is darker by the
critical difference and no sample between the two is brighter than frame `k`. Falling is the
mirror image. The pseudocode is in
[Analysis model](../architecture/analysis-model.md#transition-detection). The rule applies under
every rule set; 66 ms is the Trace proposal's number and the only published time
limit.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1a for the 66 ms, which only the Trace proposal states, confirmed by step 1b on Trace's lists for
the other rule sets; the stricter reading for the new-extreme form, which media at 30 frames per
second can't test.

### Consequences

* Good, because 137 of 138 broadcast expectations and 172 of 176 Trace expectations agree, and the
  remaining ones are errors in the media.
* Good, because a transition found at one frame rate is found at a higher one.
* Bad, because each pixel keeps the samples of the last 66 ms: one at 30 frames per second, three
  at 60, seven at 120.
* Bad, because at 60 frames per second the lookback covers 50 ms, since four frame intervals are
  66.7 ms. A change must reach the critical difference within three frames there.

### Confirmation

`broadcast_30fps_01/f006l034` and `trace24_30fps_01/f003l032` must pass on luminance, and Trace's
three-level failing patterns such as `f031` must fail. Tests must hold the six sequences of the
worked example in the analysis model page, at the frame rates given there.

## Pros and Cons of the Options

### Difference between neighbouring frames

A transition exists when two consecutive frames differ by the critical difference.

* Good, because it needs one stored frame.
* Good, because at 30 frames per second it gives the same results as the chosen option.
* Bad, because its meaning changes with the frame rate: the same fade counts at 30 frames per
  second and not at 120.

### Sum of changes between a low and a high, with no time limit

A transition exists once the luminance has moved by the critical difference since the last
turning point, however long that took.

* Good, because it is the literal reading of "adjacent peaks and valleys".
* Bad, because Trace expects `f006l034` to pass: it steps 0.342, 0.440, 0.539 over 66.7 ms, each
  step below 0.1. This option fails it and agrees with 133 of 138 broadcast expectations and 168
  of 176 Trace expectations.
* Bad, because every slow fade becomes a transition.

### New extreme within a 66 ms lookback

A transition exists when the current sample is the highest or lowest since an earlier sample
inside the lookback and differs from it by the critical difference.

* Good, because it meets all drivers.
* Good, because a small dip inside a rise does not hide the rise: 0.30, 0.36, 0.35, 0.41 at 60
  frames per second is one rising transition.
* Good, because a small rise after a fall does not count as a new rising transition: in 0.0,
  0.70, 0.58, 0.63 the last sample is only 0.05 above the low before it.
* Bad, because Trace's media, all at 30 frames per second, can't tell it from the frame
  difference. The choice between the two rests on the stricter reading.

## More Information

Two frames at 30 frames per second are 66.7 ms, just over the limit, and Trace's lists expect
exactly that case not to count. Noise can break a slow rise into pieces; a tolerance for
that is an open point for measurement on real footage and has a place in the detector, set to 0.
