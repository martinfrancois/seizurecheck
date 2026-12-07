---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A stripe that the side of a pattern cuts joins its chain at any width

## Context and Problem Statement

A chain takes the next stripe when the period that holds it is similar to the period before:
`8 * |a - b| <= 3 * max(a, b)` ([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)).
The frame's edges have their own rule: a stripe the frame cuts may make the shorter of two
periods and not the longer one, within that tolerance.

The side of a pattern cuts its outer stripes to any width, and the tolerance applies to them
like to any other stripe. Beside stripes of 60 pixels, a stripe cut to 15 pixels makes a period
of 75 next to 120, exactly at the limit, and one cut to 14 makes 74 and is no part of the
pattern.

[Issue 159](https://github.com/martinfrancois/seizurecheck/issues/159): upright stripes with a period
of 120 pixels over 888 x 584 pixels from column and row 106, 25.009% of a 1920 x 1080 frame,
whose side cuts the first stripe to 15 pixels, moving a pixel each way once a second, passed.
When the stripes move the cut stripe to 14 pixels it leaves the pattern for 0.5 s, too long to
keep its time on screen ([ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md)),
and when it returns it has to stay 0.5 s before it counts again, by which time it has left
once more. The pattern that counts is the rectangle without it, 24.6% of the frame. A still
pattern whose side cuts a stripe to 10 pixels counts as 24.6% the same way.

How wide must a stripe at the side of a pattern be to count?

## Decision Drivers

* A pattern's area is the area it covers on screen, whatever its side cuts.
* The frame's edges keep their rule: a margin of surround at the frame's edge wider than the
  stripes is no stripe (`pairs-6-from-frame-edge` and `pairs-6-to-frame-edge` in the synthetic
  set).
* No changing pattern between 25% and 40% of the frame may pass that fails today, and still
  patterns do not newly fail.
* A sliver of a stripe is no light-dark pair: the pairs and the period stay those of the whole
  stripes.
* No new number.

## Considered Options

* A chain takes one cut stripe at each end, whatever its width, for its area only
* A chain takes one cut stripe at each end, whatever its width, also toward its pairs
* Keep a pixel's time on screen through an absence of up to 0.5 s and not only under it
* Keep the tolerance

## Decision Outcome

Chosen option: "A chain takes one cut stripe at each end, whatever its width, for its area
only", because the area then follows the pattern on screen, no width is a limit that a stripe
moving by a pixel can cross, and a sliver of a stripe does not make a pattern of too few pairs
count.

The rule. A chain that starts after another stripe, not at the frame's edge, takes its first
stripe when it is no wider than the next stripe of its sense, whatever the tolerance says of the
period that holds it. A chain whose next period is outside the tolerance because it is shorter
takes the stripe that ends that period as its last when it is no wider than the one before of
its sense, and then ends. A stripe wider than its neighbour of the same sense is no cut stripe:
it stays out unless the tolerance takes it, as before. A stripe that this rule takes, and the
tolerance would not, belongs to the chain's samples and so to the pattern's area; the chain's
pairs, mean period and evenness are those of its other stripes.

### Consequences

* Good, because the scene of the issue fails, and so does a still or moving rectangle over a
  quarter of the frame whose side cuts its first stripe to any width from 1 to 15 pixels.
* Good, because no still pattern changes its verdict: the 250 encoded still patterns and the 72
  drawn ones under noise of ADR 0167 give the verdicts they gave, and so does every drift.
  Under noise of 40 code values, where noise makes slivers come and go at the side, the
  changing part of a still pattern of fine stripes grows from 1.5% of the frame to 6.1%, and
  that of the same stripes drifting slowly from 4.0% to 7.0%, far under the limit.
* Neutral, because the area of slanted stripes follows the rectangle they are drawn on more
  closely: stripes of 120 pixels at 45 degrees over half of the frame that oscillate grow from
  40.0% to 40.1% or 40.2% of the frame, over the limit for stationary patterns, and fail as one
  too.
* Good, because a pattern's pairs do not change: no drift newly fails, where counting the cut
  stripes toward the pairs made upright stripes with a period of 120 pixels over 588 columns,
  4.9 periods, drifting a pixel a frame, reach 6 pairs in some frames and not in others, and the
  pattern that came and went was changing over 30.6% of the frame.
* Bad, because a chain may take one stripe that belongs to a finer pattern beside it, where two
  patterns of different periods meet.

### Confirmation

`a_stripe_that_the_side_of_a_pattern_cuts_joins_at_any_width` in
`crates/seizurecheck-core/src/pattern/scan.rs` and
`a_pattern_that_oscillates_once_a_second_over_a_quarter_fails` in
`crates/seizurecheck-core/tests/pattern/oscillation.rs`. `write_chains` in `scan.rs` points here.

## Pros and Cons of the Options

### A chain takes one cut stripe at each end, whatever its width, for its area only

A stripe that the side of a pattern cuts joins the chain's samples, and the pairs, the period and
evenness are those of the others.

* Good, because a pattern's area no longer depends on how wide its side cuts the outer stripes.
* Bad, because it adds a stripe's area to a chain wherever the stripe beside it is narrower, also
  when that stripe belongs to another pattern.

### A chain takes one cut stripe at each end, whatever its width, also toward its pairs

A stripe that the side of a pattern cuts joins the chain as any other stripe does.

* Good, because it is one rule for every stripe of a chain.
* Bad, because a sliver of a pixel adds half a pair: a drift whose pairs are just under the
  limit crosses it as the slivers come and go, and the pattern is changing.

### Keep a pixel's time on screen through an absence of up to 0.5 s and not only under it

A pixel that leaves the pattern for exactly 0.5 s keeps the time it was on screen.

* Good, because the issue's scene keeps its cut stripe.
* Bad, because the width at which a stripe leaves stays, so a slower oscillation, or a still
  pattern whose side cuts a stripe to 14 pixels, still passes.

### Keep the tolerance

A stripe that the side of a pattern cuts joins the chain only within the tolerance of 3/8.

* Good, because nothing changes.
* Bad, because a pattern over a quarter of the frame passes as under it whenever its side cuts a
  stripe just under the share the tolerance allows.
