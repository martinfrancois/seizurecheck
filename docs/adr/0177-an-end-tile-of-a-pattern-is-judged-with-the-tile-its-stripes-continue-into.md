---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An end tile of a pattern is judged with the tile its stripes continue into

## Context and Problem Statement

[Issue 92](https://github.com/martinfrancois/seizurecheck/issues/92) found that a tile at the start
or the end of a pattern's scan lines that holds only the pixels nearest one end of their
stripes is sorted as flowing when the pattern reverses in contrast, so its pixels count toward no
limit. [ADR 0176](0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md) closes that for
reversals: a flip that keeps both ends of its stripe is deep.

An oscillating pattern has the same hole, and that rule does not reach it, because its edges
move. Such a tile sees the end of the pattern nearer than the other end of every stripe, so
every flip with a side has the same side, whichever way the stripes move. At 1920 x 1080, stripes
with a period of 20 pixels moving to and fro by 5 pixels once every 10 frames lost up to 1.391%
of the frame from their changing area, both ends together, and at 640 x 360 up to 4.709%. An
oscillating pattern up to that much over 25% passed. The texts give a pattern that oscillates the
25% limit (Ofcom Annex 1, paragraph 5.1; ITU-R BT.1702-3, Attachment 1 to Annex 1; ISO 9241-391,
5.3.1).

The end tile of a drift that enters the pattern sees the same: flips on one side, none deep. From
the tile alone the two cannot be told apart. How is such a tile sorted?

## Decision Drivers

* An oscillating pattern over 25% fails wherever it lies against the tiles.
* A drifting pattern stays flowing, and no tile of a drift turns changing because of the rule:
  the drift tests of the synthetic set, `rings-flowing-out`, and a drift whose end tiles hold 2
  lines of its stripes.
* Where the tile alone cannot tell, the stricter reading, changing
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md), step 2), as far as
  the tile ahead can tell a drift from an oscillation. Where it cannot either, the tile stays
  flowing, because counting every such tile as changing turns the entering end of every drift
  changing (ADR 0176, "A tile that cannot be sorted counts as changing").
* No new number; the result does not depend on the order of the tiles or the number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).

## Considered Options

* Judge a flowing tile with the tile ahead of it
* A flowing tile takes the class of a changing tile ahead of it
* Only a tile at the end of a pattern takes the class of the tile ahead of it
* No rule for oscillating patterns

## Decision Outcome

Chosen option: "Judge a flowing tile with the tile ahead of it", because it is the only option
measured that removes the loss of oscillating patterns with upright and level stripes at
640 x 360 and 1920 x 1080 and leaves every drift measured exactly as it was.

The rule. A tile that is flowing by its own flips is changing when its flips and those of the
tile ahead of it, added, go against its main direction by more than a quarter: the same share of
1/4 that a flowing tile's own flips must keep
([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)).
The tile ahead is the next tile along the main direction on the side the tile's stripes continue
to: a back flip sat at the start of its stripe, so for a tile whose flips are mostly back it is
the next tile forward along the scan line, and the next one back otherwise. With and against are
the sides of the tile's own flips, also where the tile ahead flips more the other way. The sums
are those of the window, read before any tile's class is set, so the order of the tiles changes
nothing.

Why it tells the two apart. The tile ahead of an end tile holds the rest of the same stripes,
away from the pattern's end. In a drift its flips have the side of the drift, so the sum goes
against nothing and the end tile flows. In an oscillation its flips have both sides, so the sum
goes against the end tile's side and the end tile is changing. A drift tile inside a pattern sees
the same side ahead of it, so the rule turns no drift tile changing. The end tile where a drift's
stripes leave the pattern was changing before, because its flips have no side, and the rule only
reads flowing tiles.

Measured worst case, before and after, with ADR 0176 in both columns since it does not touch
oscillations. Stripes with a period of 20 pixels on a grey surround, moving to and fro by up to 5
pixels once every 10 frames, in a rectangle of about 75% by 67% of the frame, each side moved
across every offset against the tile grid as in ADR 0176. The loss is the still area less the
largest changing area, and the table adds the worst loss of the two sides. At 3840 x 2160,
every fourth offset, the row before is the commit before ADR 0176, which at the other two sizes
gave exactly the same oscillating areas as ADR 0176 alone.

| Frame, tile | Upright | Level | 45 degrees | 30 degrees |
| --- | --- | --- | --- | --- |
| 640 x 360, 8 pixels, before | 1.443% | 2.901% | 4.590% | 4.709% |
| 640 x 360, after | 0 | 0 | 0.697% | 0.264% |
| 1920 x 1080, 16 pixels, before | 0.696% | 1.391% | 1.247% | 1.207% |
| 1920 x 1080, after | 0 | 0 | 0.021% | 0.010% |
| 3840 x 2160, 32 pixels, before | 0 | 0 | 0.401% | 0.407% |
| 3840 x 2160, after | 0 | 0 | 0 | 0 |

The drifts at one period a second and at 4 pixels a frame, the fast end, gave the same flowing
area as before at every offset and orientation at 640 x 360 and 1920 x 1080, and the slow one at
3840 x 2160 too, and so did the still patterns. ADR 0176 already makes every flip of a reversal
deep; with this rule alone a reversing pattern lost up to 0.257% of a 640 x 360 frame and
nothing at 1920 x 1080.

What is left (step 4). Slanted stripes still lose a little where a rectangle cuts them: a tile
that holds the last 2 columns of stripes at 45 degrees sees few flips whose primary direction
stays the same and is stationary, and a tile whose primary direction differs from that of the
tile ahead is judged by the flips of its own direction. Both are in the known limits of the
[pattern model](../architecture/pattern-model.md#known-limits). Stripes that move to and fro by
much less than their width flip only near their edges, and a tile where fewer than half of the
pattern pixels flip is stationary, a rule this record does not touch ([issue
102](https://github.com/martinfrancois/seizurecheck/issues/102)). An oscillation of stripes 60
pixels wide by 5 pixels over half of a 1920 x 1080 frame had no changing tile before or after.
Stripes with a period of 20 pixels moving by 1 pixel lost up to 20% of their area from the
changing area before and after. Moving by 2 pixels, they lost up to 1.252% of a 1920 x 1080
frame before, and up to 0.372% after, at 30 degrees: an end tile that holds only the middle of a
stripe the rectangle cuts never flips, so it is stationary, not flowing, and this rule does not
read it.

Deciding steps. No text or tool says how to judge motion at the end of a pattern (steps 1a to
1d). The rule adds no number. Step 2: on the 118 tests of the synthetic set, with both rules, no
verdict and no warning moved. The largest changing area grew in two reversing tests, toward the
area they draw: `iso-changing-6-pairs` from 43.54% to 51.01% of the frame, which draws 50.9%,
and `reverse-1hz-20` from 19.17% to 19.27%, which draws 20.2%. On the 49 clips and time ranges
of the real footage no verdict moved, harmless or flashing. No verdict of the reference set
changes, so step 3 does not apply, and the stricter reading stands.

### Consequences

* Good, because an oscillating pattern of upright or level stripes over 25% fails wherever it
  lies against the tiles, at 640 x 360, 1920 x 1080 and 3840 x 2160, and slanted ones lose
  nothing at 3840 x 2160.
* Good, because no drift measured lost flowing area, at the slow end or the fast end.
* Good, because it reuses the share of flips against the direction and needs no new number.
* Bad, because where two drifts in opposite directions meet along the scan line, the tile at the
  meeting line is changing: the tile ahead flips the other way. That is a band one tile wide; no
  test or clip holds such a picture.
* Bad, because motion is still judged a tile at a time, and the rule looks one tile ahead only.
  Slanted stripes keep a small loss at their cut ends, see above.
* Bad, because each flowing tile reads the sums of one more tile per frame. In
  `cargo xtask benchmark` against the commit before, two runs on a machine shared with other
  work gave the head 98% to 111% and 97% to 107% of the base's time, inside the 5/4 the
  benchmark allows. The largest, binary noise on one thread, was 111% and then 105%, while the
  times of both builds moved by up to a third between the runs.

### Confirmation

`a_flowing_tile_is_changing_when_the_tile_its_stripes_continue_into_turns_back` and
`a_flowing_tile_is_judged_only_with_the_tile_ahead_of_it` in
`crates/seizurecheck-core/src/pattern/motion.rs` test the rule on two tiles, and
`a_step_along_a_line_is_the_step_from_one_sample_to_the_next` in `scan.rs` ties the step to the
scan. `an_oscillating_pattern_over_a_quarter_fails_wherever_it_lies_against_the_tiles` and
`a_drifting_pattern_whose_end_tiles_hold_two_lines_of_a_stripe_flows` in
`crates/seizurecheck-core/tests/pattern/tile_edges.rs` test both sides, and
the four tests `every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_<n>`
hold the drift tests of the synthetic set.

## Pros and Cons of the Options

### Judge a flowing tile with the tile ahead of it

The flips of a flowing tile and of the next tile along its main direction, on the side its
stripes continue to, are added and tested against the tile's own direction.

* Good, because it removes the loss of oscillating upright and level stripes and leaves every
  drift as it was.
* Good, because the tile ahead is fixed by the tile's own flips, with no search and no order.
* Bad, because two tiles in a row that both see only one end of a stripe judge each other, so
  stripes much wider than a tile that oscillate by more than a tile keep a loss. None was
  measured.

### A flowing tile takes the class of a changing tile ahead of it

A flowing tile is changing when the next tile along the scan line, on the side its stripes
continue to, is changing for any reason.

* Good, because it removes the loss of oscillating patterns as well: 0 for upright and level
  stripes, and 0.267% of a 640 x 360 frame at 45 degrees.
* Bad, because the end tile where a drift's stripes leave the pattern is changing, and the tile
  behind it then turns changing too. The part of a drift at one period a second that did not
  flow grew from 1.113% to 2.700% of a 1920 x 1080 frame at 30 degrees and from 5.172% to
  9.515% of a 640 x 360 frame. No measured verdict moved, but drifts turned changing because of
  the rule.

### Only a tile at the end of a pattern takes the class of the tile ahead of it

As the option before, but only for a tile whose neighbour behind it along the scan line holds no
pattern pixel, the end of the pattern.

* Good, because drifts stay as they were, but for the fast drift at 30 degrees, whose part that
  did not flow grew from 1.816% to 1.837% of a 1920 x 1080 frame.
* Bad, because at 640 x 360 the end of an oscillating pattern is often a second tile, whose
  neighbour behind holds a few pattern pixels: upright and level stripes kept their loss of
  1.443% and 2.901%.

### No rule for oscillating patterns

ADR 0176 alone.

* Good, because nothing more changes.
* Bad, because oscillating patterns keep the loss of up to 1.391% of a 1920 x 1080 frame and
  4.709% of a 640 x 360 frame, a pass where the texts demand a fail.

## More Information

A pattern failure names this record as the interpretation
`an-end-tile-is-judged-with-the-tile-ahead`, whose lenient reading needs a second pattern check
([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)).

The measurements ran on the scratch harness of the change that added this record, against the
commit before it, ADR 0176 alone, and each option on top of ADR 0176, with the analysis of
ITU-R BT.1702-3 alone and 30 frames per case. The drifts moved by one period a second, 2/3 of a
pixel a frame, and by 4 pixels a frame.
