---
status: accepted
date: 2026-11-17
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A tile whose stripes step one way and back is changing

Narrowed by [ADR 0239](0239-follow-pulsing-stripes-two-samples.md), which gives two-sample stripes
a level and lets the pulse track follow a two-sample shift.

## Context and Problem Statement

The motion stage sorts a tile by the pixels that change between light and dark, by the moves of
the ends of its stripes and by the way its edges went
([ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md)). A pattern
whose light stripes get darker and lighter in place changes no pixel's polarity and moves no
end, so it is stationary.

[Issue 149](https://github.com/martinfrancois/seizurecheck/issues/149): still upright stripes with a
period of 20 or 120 pixels over half of a 1920 x 1080 frame, whose light stripes go from about
200 to about 109 cd/m2 and back three times a second, are stationary in every tile. Over 30.6% of
the frame such a pattern passes. The texts put stripes that flash at the limit of 25% (Ofcom
Annex 1, paragraph 5; ITU-R BT.1702-3, Attachment 1 to Annex 1; ISO 9241-391, 5.3.1).

ADR 0167 built a rule that followed the mean level of a neighbourhood's light and dark stripes,
and took it out again: it failed still stripes that fade in and out, a cut between two patterns
in one place, a drift of stripes of two levels and slow drifts of stripes as narrow as their
soft edges ([issue 180](https://github.com/martinfrancois/seizurecheck/issues/180)), and it missed
coarse stripes and neighbours that pulse in opposite phase.

How should the motion stage see stripes that pulse in place, and pass those that only change
the level of a place?

## Decision Drivers

* The issue's scene is changing in whole, and so are neighbouring stripes that pulse in opposite
  phase and stripes that pulse while they drift.
* The scenes of ADR 0167's table pass, and so does one step of the level, as at a change of
  exposure.
* Still patterns stay stationary: the 250 encoded still patterns and the 72 drawn ones under
  noise of ADR 0167.
* Numbers come from a source or a measurement.

## Considered Options

* A stripe that steps one way and back within 0.5 s pulses
* The level of a neighbourhood's light and dark stripes
* Keep stripes that pulse in place stationary

## Decision Outcome

Chosen option: "A stripe that steps one way and back within 0.5 s pulses", because it makes
the issue's scenes changing in whole and passes every scene of ADR 0167's table.

The rule. Each pattern pixel takes the level of its stripe: the mean luminance of the stripe's
samples along the pixel's primary direction, without the sample at each end. A stripe with fewer
than 3 samples, or with an end out of the frame map's reach, has none. The pixel follows that
level while it keeps its stripe: the same polarity and direction as in the frame before, and each
end within one sample of where it was. It takes the level at the first frame that keeps the
stripe and reads none while the stripe does not, so a pan costs no more than before. It keeps
the level of its last step, and the level steps
when it differs from that by the critical difference of the rule set, which the scan already
uses for an edge. A step the other way than the pixel's last step, while that step lies in the
window of 0.5 s, is a pulse. A pulse counts toward a tile's flashing with the pixels that return
after an absence, at the share of 1/2 of its pattern pixels that the flips and the returns
already use, so no number is new but the samples left out.

* The level is that of one stripe. A stripe of another level that drifts into a place, or
  another pattern after a cut, makes the pixel start over, and neighbouring stripes in opposite
  phase each pulse where their mean over a place stays level.
* One step makes no pulse, and a fade out that comes more than 0.5 s after the fade in makes
  none either.
* The mean over a stripe keeps noise from stepping. Leaving out the sample at each end keeps the
  slope of a soft edge out of the level: an edge lies at the middle between its two stripes
  ([ADR 0207](0207-an-edge-lies-at-the-middle-between-its-two-stripes.md)), so the first sample
  of a stripe lies on a slope of up to 2 pixels.
* A tile whose pulses within the window reach half of its pattern pixels marks a turn for the pixels whose stripes end
  in it, so the tiles inside a dark stripe between light stripes that pulse are changing with
  them.

### Measured

All scenes at 1920 x 1080 and 30 frames per second under ITU-R BT.1702-3, against `main` before
this record:

| Scene | Before | With the rule |
| --- | --- | --- |
| The issue's stripes, period 20 or 120, over half of the frame, hard edges or ramps of 2 pixels | stationary in every tile | changing in all of the pattern |
| The same over 30.6% of the frame, every other light stripe half a cycle late | pass | fail, changing |
| The same, all in phase, moving a pixel every 5 or every 30 frames | pass | fail, changing |
| The same, still, with the dark stripes going from code value 20 to 120 and back instead | period 20 passes; period 120 fails, changing | fail, changing |
| The fade, the cut, the drift of two levels and the 12 drifts of narrow stripes of ADR 0167's table, and one step from 200 to 109 cd/m2 | pass | pass |

The samples left out at each end were measured on those scenes and on light stripes that pulse
with periods of 4 to 10 pixels:

| Left out at each end | Drifts of narrow stripes that fail | Narrowest pulsing stripes that fail |
| --- | --- | --- |
| none | 5 of 12 | period 4 |
| 1 sample | none | period 6 |
| 2 samples | none | period 10 |

One sample is the least that passes every drift, and the stricter of the two that do. With none
or with 2, the 72 drawn stills under noise kept their verdicts and changed their changing area
by 0.04 points of the frame at most.

On the sets of ADR 0167: none of the 72 drawn stills under noise and no attack scene changes its
verdict or its changing area, but the four scenes of light stripes that pulse, which are now
changing in whole. None of the 250 encoded stills changes its verdict; one
that fails already starts its second changing span a frame earlier.

### Consequences

* Good, because stripes that pulse in place are changing, coarse ones and opposite phases too.
* Good, because the level of a stripe tells a stripe that changes from a place that another
  stripe enters, which a level over a place cannot.
* Bad, because stripes of fewer than 3 samples have no level: light stripes of 2 pixels that
  pulse stay stationary.
* Bad, because a pixel follows its stripe only while each end moves by a sample a frame at most,
  so stripes that pulse while they move faster are judged by their flips alone.
* Bad, because the detector keeps 12 bytes more per pixel, and the motion stage reads the
  luminance of each stripe once a frame (Cost, below).

### Confirmation

`crates/seizurecheck-core/tests/pattern/pulse.rs` holds the scenes of the issue and of ADR 0167's
table: `stripes_that_pulse_in_place_are_changing`,
`stripes_that_pulse_in_opposite_phase_or_while_they_drift_and_dark_ones_are_changing` and
`a_fade_a_cut_a_drift_of_two_levels_and_a_step_pass`, and tests the window of 0.5 s at every
frame rate and at variable frame times.
`a_stripe_steps_back_by_the_critical_difference_within_the_window` in
`crates/seizurecheck-core/src/pattern/motion.rs` tests the steps, and `level.rs` points here.

## Pros and Cons of the Options

### A stripe that steps one way and back within 0.5 s pulses

The rule above.

* Good, because it follows one stripe over time, so a stripe that changes and a stripe that
  another replaces are told apart.
* Good, because its numbers are the critical difference, the window and the share that the
  motion stage already uses, and the sample at each end, which a measurement chose.
* Bad, because it reads the luminance of every stripe again in the motion stage, and keeps a
  level and a step per pixel.

### The level of a neighbourhood's light and dark stripes

ADR 0167's rule: per stripe the lightest or darkest sample around its centre, as a mean over the
tile and its eight neighbours, and a stationary tile is changing when that level stepped one way
and later the other.

* Good, because it keeps a level per tile and not per pixel.
* Bad, because it fails the fade, the cut, the drift of two levels and 10 of 12 slow drifts of
  narrow stripes with soft edges, and it misses coarse stripes and opposite phases
  ([issue 149](https://github.com/martinfrancois/seizurecheck/issues/149)).

### Keep stripes that pulse in place stationary

A tile is changing only by its flips, the moves of its stripes' ends and its returns, as before.

* Good, because nothing changes.
* Bad, because the issue's scene keeps passing up to 40% of the frame.

## More Information

### Cost

Memory, measured with the pattern speed example on one thread: the peak of the pattern check on
a uniform grey 1920 x 1080 frame goes from 120 to 144 MiB, the 12 bytes per pixel of the track,
a level, the frame of the last step and its way. The levels themselves are not kept.

Time, as 26 pairs of the old and the new build run in turn on the same 8 processors at a load of
28 to 33: the pattern check on stripes with a period of 20 pixels takes 6.9% longer at the median,
at most 7.5% at a confidence of 95% by the sign test, and all six rule sets on a pan of SDR video
3.1% longer, at most 5.4%. A first build that took the level of every pixel at every frame cost
10.9% at the median on the pan, so a pixel takes it only while it keeps its stripe.
