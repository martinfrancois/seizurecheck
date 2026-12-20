---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Follow a pulse two samples along its stripe

Narrowed by [ADR 0244](0244-count-single-sample-pulses.md), which admits single samples with agreeing neighbours.

Narrowed by [ADR 0455](0455-count-a-displayed-pulse-during-a-pan.md), which follows larger shifts when neighbouring stripes agree.

## Context and Problem Statement

The pulse rule in [ADR 0226](0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md)
trims one sample at each edge and follows a stripe while it stays at the same pixel. A stripe two
samples wide has no interior after the trim. A stripe moving two pixels per frame resets the
pulse track at each pixel. Both effects let a pulsing pattern pass over 30.6% of the frame.
How should the check keep the level and history in these two cases?
[Issue 234](https://github.com/martinfrancois/seizurecheck/issues/234)

## Decision Drivers

* Both pulsing patterns from the issue must fail as changing.
* The same moving pattern without a pulse must pass.
* Preserve the verdicts of the slowly drifting stripes with soft edges and the still patterns
  from ADR 0167.

## Considered Options

* Average a two-sample stripe only when its samples agree and follow its track
* Average every two-sample stripe
* Use the brighter light sample or the darker dark sample
* Keep the track at one pixel and allow larger moves of its edges
* Search across a range of shifts

## Decision Outcome

Chosen option: "Average a two-sample stripe only when its samples agree and follow its track",
because it detects both pulses from the issue and keeps the unpulsed drift controls passing.

A stripe two samples wide takes their mean when their difference does not reach the rule set's
critical difference. A pair that reaches it has no level and resets the pulse track. One sample
can lie on a soft edge whose luminance changes as the stripe moves. A wider stripe keeps the
edge trim. A stripe of one sample still has no level. Using that sample as a level made some slow
drifts with soft edges fail.
[Issue 241](https://github.com/martinfrancois/seizurecheck/issues/241)

Keep the existing local track when both edges are within one sample of their prior positions.
Otherwise, look two samples in each direction along the primary scan line in the previous
frame. Carry the track only when exactly one position matches both edge distances, the polarity
and the primary direction. Two samples must be less than half the stripe period. This avoids
carrying a track where two repeated stripes can match. The level still has to step one way and
back within the 0.5 s window to count as a pulse.

### Consequences

* Good, because narrow stripes that pulse in place and the two-pixel-per-frame example can be
  counted as changing with the existing pulse rule.
* Bad, because the motion window needs one extra 12-byte track per pixel to let each band read
  the previous frame's tracks.
* Bad, because a single sample or a critically different pair has no level. A shift of more
  than two samples can also break the track.

### Confirmation

The `issue_234_` tests in `crates/seizurecheck-core/tests/pattern/pulse.rs` exercise both original
cases and the same two-pixel-per-frame motion without pulsing.
`narrow_stripes_with_one_pixel_soft_edges_can_drift_without_pulsing` checks the one-pixel-soft-edge
case. The fade, cut, two-level drift, step and twelve narrow drifts run in the same test module.

## Pros and Cons of the Options

### Average a two-sample stripe only when its samples agree and follow its track

Take the mean of the narrow stripe's two samples when their difference stays below the critical
difference. Transfer a track only after a unique match at two samples when the local match fails.

* Good, because the check follows two samples with a common level and resets the track when a
  soft edge leaves one sample critically different.
* Bad, because each band needs read access to the previous tracks, including those of its neighbours.

### Average every two-sample stripe

Take the mean even when one sample lies on a steep part of a soft edge.

* Good, because a narrow stripe supplies a level whenever both samples are in reach.
* Bad, because the one-pixel-soft-edge drift in the regression fails all four pattern rule sets
  with a changing area of 635,052 pixels under ITU-R BT.1702-3.

### Use the brighter light sample or the darker dark sample

Choose the more extreme sample of the pair, which can stay on the level part of the stripe while
the other sample crosses a slope.

* Good, because the one-pixel-soft-edge drift passes and both pulse regressions still fail.
* Bad, because the existing period-four black-and-white drift with two-pixel-soft edges at
  51/1,024 pixel per frame fails all four pattern rule sets.

### Keep the track at one pixel and allow larger moves of its edges

Raise the local limit on how far each edge may move in a frame.

* Good, because it keeps only one track per pixel.
* Bad, because a stripe loses its history when it moves off a pixel. A pixel can also accept a
  stripe whose width changed by more than the current rule allows.

### Search across a range of shifts

The prototype searches for the matching place of the stripe under half a period away. It also
accepts a small difference in the distance to one end on some stripes.

* Good, because it covers more speeds and narrow stripes whose track would otherwise run off
  each pixel after a few frames.
* Bad, because it changes matching for a wider range of inputs and searches more of the previous
  frame per pixel. The issue's acceptance cases need a two-sample match.

## More Information

On Linux x86-64, the two-pixel stripes pulsing in place and the period-20 stripes pulsing at
two pixels per frame went from pass to fail under all four pattern rule sets. The unpulsed
two-pixel-per-frame control passed. The twelve slow drifts with soft edges, the fade, the cut,
the drift of two levels and the step also passed.

For the earlier unconditional mean, the 72 drawn stills and 250 encoded stills of ADR 0167
matched the ITU-R BT.1702-3 results
recorded at `bcc81e68`, whose pattern core is the same as at `5ea9440c`, the base of this
change. The encoded comparisons used the same pinned FFmpeg archive, `v9.0.2-1`. There were
233 passes and 17 failures in both runs. The one-pixel lines from issue 241 still passed at
spacings of 4, 6, 8, 12 and 20 pixels under all four rule sets.
