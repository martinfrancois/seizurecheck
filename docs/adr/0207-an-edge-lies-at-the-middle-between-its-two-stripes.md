---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An edge lies at the first sample past the middle between its two stripes

## Context and Problem Statement

The pattern scan follows the extreme of the current stripe along a line and finds an edge at the
first sample that differs from that extreme by the critical difference
([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). On a soft edge that
sample lies on the far shoulder, just past the first 20 cd/m2 of the rise.

[ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) reads the moves
of edges, and two defects of the scan show through it:

* [Issue 156](https://github.com/martinfrancois/seizurecheck/issues/156). Compression makes the edges
  of a still picture a little sharper at each I-frame and softer in the frames after it. The
  shoulder moves by a sample with it, on every line of a tile in the same frame, and the motion
  stage reads stripes that move to and fro. Of 150 encoded still patterns over 30.6% of the
  frame at noise strengths 0 to 4, 20 failed the 25% limit as changing, 17 of them by this.
* [Issue 157](https://github.com/martinfrancois/seizurecheck/issues/157). With the edge on the
  shoulder, a light stripe between two soft edges is narrower than the dark one next to it, or
  wider. The flips that noise causes at the edges then have a side
  ([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)), the tile flows by its flips,
  no edge moves with them, and ADR 0167 makes it changing. 3 more of the 150 failed by it.

Both err on the strict side: still patterns fail a limit meant for patterns that change. Where
does the scan put an edge, so that it stays in place when only the steepness of the edge
changes?

## Decision Drivers

* A still pattern is stationary, whatever the codec does to the steepness of its edges.
* No changing pattern between 25% and 40% of the frame may pass that fails today: the scenes of
  the closed issues [130](https://github.com/martinfrancois/seizurecheck/issues/130), [132](https://github.com/martinfrancois/seizurecheck/issues/132), [137](https://github.com/martinfrancois/seizurecheck/issues/137), [138](https://github.com/martinfrancois/seizurecheck/issues/138), [139](https://github.com/martinfrancois/seizurecheck/issues/139)
  and [144](https://github.com/martinfrancois/seizurecheck/issues/144), and the attacks of ADR 0167.
* Which samples belong to a pattern does not change: the same edges, chains, periods and pairs,
  so the band, the regularity and the area stay as they are.
* Integer arithmetic, the same on every platform
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* No new number.

## Considered Options

* The first sample past the middle of the two extremes in luminance
* The first sample past the middle of the square roots of the two extremes
* Leave the edge at the first sample that differs critically

## Decision Outcome

Chosen option: "The first sample past the middle of the two extremes in luminance", because 30
of the 43 encoded stills that fail today pass with it, and it gives no drawn still a new changing
failure, where the square-root middle gives 8.

The rule. The scan finds its edges as before. Then each edge between two stripes, but not the two
the frame's edges add, moves to the first sample on the new stripe's side of the middle between
the extreme of the stripe before and that of the stripe after: for a rising edge a sample at or
above the middle, for a falling one at or below. From the sample the scan found, the edge walks
back while the sample before it is past the middle too, or else forward to the first sample that
is, so it lands on the first sample of the run past the middle that holds the found sample. A
noisy sample before that run that happens to cross the middle does not move the edge. The middle
itself belongs to the new stripe. The comparison is `2v >= a + b` for a rising edge and
`2v <= a + b` for a falling one, in the integer luminance units of the scan, so it needs no
division. The
extreme of the stripe before lies before the edge and is not past the middle, and that of the new
stripe lies at or after it and is past the middle, so the move stays between the two and the
edges keep their order.

Why the middle stays where it is. A codec that makes an edge sharper or softer moves the samples
on either side of it toward or away from their stripes, about as much on each side. The shoulder
moves with that, and the place where the profile crosses its middle does not. Measured on the
encoded stills of issue 156, the upright black and white edges keep that place within 0.016
pixels over 60 frames while their steepest step changes from 149 to 189 code values.

The stills at 45 degrees as MPEG-2 at 3 Mb/s pass too. Their edges do move on screen, by 0.33 to
0.40 pixels for one frame at each I-frame ([issue 156](https://github.com/martinfrancois/seizurecheck/issues/156)). That is less than half a pixel, the least
movement each way that ADR 0167 holds the detector to.

Why issue 157 closes too. With the edge at the middle, the light and the dark stripes of an even
pattern have the same width, so the flips of noise at the edges have no side and the tile is
stationary.

What is left. Where a sample of the edge lies close to the middle itself, compression can still
move it across: the upright black and white stripes of a period of 20 pixels as MPEG-2 at 3 Mb/s
have their edge samples at code values 183 to 210, close to the middle of black and white in
luminance at about code value 180. 4 of those 5 videos fail as changing where they passed today,
[issue 205](https://github.com/martinfrancois/seizurecheck/issues/205).

### Consequences

* Good, because 30 of the 43 encoded still patterns that fail today pass, all 20 of those at
  noise strengths 0 to 4, and the drawn stills under noise lose their changing failures but
  one.
* Good, because the stripes of the soft-edged scene of [issue 130](https://github.com/martinfrancois/seizurecheck/issues/130) under noise are stationary
  over the whole pattern, and no part flows or changes.
* Good, because the edges, chains and pairs stay where the critical difference finds them, and
  only their position moves.
* Bad, because 4 encoded stills newly fail, all of one picture at one codec and rate, and a
  still pattern whose edge has a sample at the middle can still read as moving.
* Neutral, because a pattern of stripes that drifts by 0.67 pixels a frame under a noise of 4
  code values, which was changing over 49.6% of the frame, now flows and passes, the class
  ADR 0100 gives a drift.

### Confirmation

`an_edge_lies_at_the_first_sample_past_the_middle_between_its_stripes`,
`an_edge_that_gets_sharper_keeps_its_place` and
`the_middle_is_taken_between_the_extremes_of_the_two_stripes` in
`crates/seizurecheck-core/src/pattern/scan.rs`;
`a_still_pattern_whose_edges_get_sharper_and_softer_stays_stationary`, the period of 8 pixels
in `a_still_pattern_under_noise_stays_stationary` and
`still_fine_stripes_with_soft_edges_never_flow_under_noise` in
`crates/seizurecheck-core/tests/pattern/oscillation.rs`. `move_to_the_middle` in `scan.rs` points
here.

## Pros and Cons of the Options

### The first sample past the middle of the two extremes in luminance

Each edge moves to the first sample at or past the arithmetic mean of the two stripes' extremes
in cd/m2, as the decision outcome describes.

* Good, because the drawn stills under noise lose changing area: at a noise of 2 and 4 code
  values, 2 and 7 of 24 have a changing failure today, 0 and 1 with this option.
* Good, because it is one sum and one comparison per sample it walks.
* Bad, because the middle of black and white in luminance lies at a code value of about 180,
  on the light shoulder of an edge between them, where compression changes the samples most.

### The first sample past the middle of the square roots of the two extremes

The middle between `sqrt(a)` and `sqrt(b)`, compared without a root: `4v - a - b` against
`2 sqrt(ab)`, squared in 128 bits. It lies closer to the middle of the code values, at about
code value 141 between black and white.

* Good, because on the encoded stills it does better: 7 fail of the 140 that hold every one
  that fails today or with the other option, where the linear middle has 17.
* Bad, because 8 drawn still patterns under noise, between code values 120 and 60 with soft
  edges, gain a changing failure over 30% to 50% of the frame where they have none today. Those
  patterns cover half of the frame and fail the stationary limit anyway; over 30% they would
  newly fail.

### Leave the edge at the first sample that differs critically

The scan keeps the edge where it finds it, on the far shoulder of a soft edge.

* Good, because nothing moves.
* Bad, because 20 of 150 ordinary encoded still patterns at noise strengths 0 to 4 keep failing
  as changing, and issue 157 stays open.

## More Information

Measured on `main` at [96f9891](https://github.com/martinfrancois/seizurecheck/commit/96f9891) and on
the code of this change, with FFmpeg 8.1.3, on the sets of ADR 0167: 250 encoded still patterns
over 30.6% of the frame, 10 pictures at 5 noise strengths, each as FFV1, H.264 at 1 and 8 Mb/s
and MPEG-2 at 3 and 15 Mb/s; and the drawn scenes of its table, run in the detector with the
rule set of ITU-R BT.1702-3.

| | `main` | Linear middle, chosen | Square-root middle |
| --- | --- | --- | --- |
| Encoded stills that fail, strength 0 to 4, of 150 | 20 | 2 | 2 |
| Strength 8, of 50 | 9 | 3 | 1 |
| Strength 16, of 50 | 14 | 12 | 4 |
| Drawn stills with a changing failure, noise of 1, 2 and 4 code values, of 24 each | 0, 2 and 7 | 0, 0 and 1 | 4, 4 and 4 |

The square-root column counts 140 of the 250 encoded videos, which hold every video that fails
on `main` or with the linear middle.

The encoded stills that fail on `main` and pass with this change: at 45 degrees with a period of
20 pixels, black and white, MPEG-2 at 3 Mb/s at noise 0, 2 and 4 and at 15 Mb/s at noise 2;
upright with a period of 20 pixels between code values 120 and 60, H.264 at 8 Mb/s at noise 0
and 8, at 1 Mb/s at noise 8, and MPEG-2 at 15 Mb/s at noise 0, 2, 4 and 16 and at 3 Mb/s at
noise 0, 2, 4 and 8; upright with a period of 8 pixels, black and white, MPEG-2 at 3 Mb/s at
noise 2 and 4 and at 15 Mb/s at noise 4; upright with a period of 8 pixels between 120 and 60,
FFV1 at noise 2, 4 and 8, H.264 at 8 Mb/s at noise 8, and MPEG-2 at 15 and 3 Mb/s at noise 2, 4,
8 and 16. The 4 that newly fail are the upright black and white stripes with a period of 20
pixels as MPEG-2 at 3 Mb/s at noise 2, 4, 8 and 16.

In the drawn scenes, of the 26 sets of the table (oscillations, pans, drifts, zooms, bands,
pulses, shakes, small and large frames), no scene gains changing area, and the drift above is
the only scene that fails on `main` and passes. 19 drawn stills under noise, the scene of issue
130 and the long soft-edged still lose changing area. Every other scene gives the same verdicts
and areas.
