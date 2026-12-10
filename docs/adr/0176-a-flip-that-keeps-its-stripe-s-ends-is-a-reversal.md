---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A flip that keeps both ends of its stripe is a reversal

## Context and Problem Statement

The motion stage sorts each tile into stationary, changing or flowing by the flips of its
pattern pixels over 0.5 s ([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)). A
flip has a side, back or forward, by the end of the stripe the pixel sat nearer to, and it is
deep when the nearer end is at least a quarter of the stripe's width away. A drift flips the
pixels at one end of each stripe, all on one side. A reversal of contrast flips every pixel, and
its deep flips and its flips on both sides make the tile changing.

That holds only where a tile sees whole stripes.
[Issue 92](https://github.com/martinfrancois/seizurecheck/issues/92) found the case where it does
not: upright stripes with a period of 20 pixels over `rect(110, 110, 804, 645)` at 1920 x 1080,
reversing every 8 frames, 25.009% of the frame, pass under all four rule sets with a pattern
rule. Column 110 starts a stripe 10 pixels wide, and the tile column from column 96 holds only
columns 110 and 111. Their nearer end is 0 and 1 pixels away, so on every reversal both flips
are back and neither is deep, and the tile flows. Flowing tiles count toward no limit, and the
1,290 pixels of that tile column take the changing area under 25%.

The same happens inside a pattern of coarse stripes. Stripes 60 pixels wide have 15 pixels at
each end whose flips are not deep, and a tile of 16 that lies among them sees one side only. A
reversing pattern with a period of 120 pixels lost up to 26.1% of its own area that way.

A pass where the texts demand a fail (Ofcom Annex 1, paragraph 5.1; ITU-R BT.1702-3, Attachment
1 to Annex 1; ISO 9241-391, 5.3.1) is the side the tool must not err on. How does the motion
stage tell a reversal from a drift where a tile sees only the end of a stripe?

## Decision Drivers

* A reversing pattern over 25% fails wherever it lies against the tiles and whatever the width
  of its stripes.
* A drifting pattern stays flowing: the drift tests of the synthetic set, `rings-flowing-out`,
  and a drift whose end tiles hold 2 lines of its stripes.
* No new number without a source or a measurement
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md)).
* Integer comparisons on what the frame map already holds per pixel, so that every platform and
  every number of threads gives the same result
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).

## Considered Options

* A flip that keeps both ends of its stripe is deep
* Judge each flowing tile with the tile ahead of it, and nothing per pixel
* A flowing tile takes the class of a changing tile ahead of it
* A tile that cannot be sorted counts as changing

## Decision Outcome

Chosen option: "A flip that keeps both ends of its stripe is deep", because it is the only
option measured that removes the loss of reversing patterns at every position, frame size and
stripe width, with no new number and no change for any drift.

The rule. A flip whose stripe has the same distance to its start and to its end in both frames
is deep. The frame map holds these two distances per pixel for the pixel's primary direction,
and the flip already needs the same primary direction in both frames. In a reversal no edge
moves, so every pixel keeps both distances and every flip is deep, at the ends of a pattern and
inside wide stripes alike. In a drift by `j` pixels a frame, a flipped pixel leaves a stripe of
width `w` and joins the stripe behind it, of width `w'`, at the other end. It keeps both
distances only when `j = w'` and `w = w'`: a drift by exactly half a period a frame on equal
stripes. Such a drift looks the same as a reversal frame by frame, and it lies far past the fast
end of a sixth of a period a frame, where a drift is changing anyway. No other motion keeps both
distances, so no drift and no oscillation changes class.

Measured worst case, before and after. Stripes with a period of 20 pixels, reversing every 8
frames, on a grey surround, in a rectangle of about 75% by 67% of the frame. The left and top
sides moved together across every offset against the tile grid, then the right and bottom
sides; at 3840 x 2160 every fourth offset. The loss is the area of the same rectangle still,
less the largest changing area of the reversing one, and the table adds the worst loss of the
two sides. At 3840 x 2160 the row after is with the rule of
[ADR 0177](0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md)
too, which on its own leaves a loss at 640 x 360.

| Frame, tile | Upright | Level | 45 degrees | 30 degrees |
| --- | --- | --- | --- | --- |
| 640 x 360, 8 pixels, before | 0.415% | 0.832% | 0.774% | 0.730% |
| 640 x 360, after | 0 | 0 | 0 | 0 |
| 1920 x 1080, 16 pixels, before | 0.208% | 0.417% | 0.392% | 0.368% |
| 1920 x 1080, after | 0 | 0 | 0 | 0 |
| 3840 x 2160, 32 pixels, before | 0.068% | 0.138% | 0.002% | 28 pixels |
| 3840 x 2160, after | 0 | 0 | 0 | 0 |

With a period of 120 pixels at 1920 x 1080, every second offset, the changing area of the
reversing rectangle missed up to 14.2% of the pattern upright, 15.0% level, 26.1% at 45 degrees
and 24.6% at 30 degrees before, and 0 after, with both rules. The losses inside the pattern come
from tiles among the 15 pixels at an end of a stripe 60 pixels wide.

A drift at one period a second and a drift of 4 pixels a frame, the fast end, kept exactly the
same flowing area at every offset at 640 x 360 and 1920 x 1080, and an oscillation kept exactly
the same changing area. At 3840 x 2160, every fourth offset, the drift at one period a second
kept exactly the same area with both rules. A flashing pattern lost nothing before or after.

Deciding steps. No text or tool says how to tell a reversal from a drift (steps 1a to 1d), and
the rule adds no number. Step 2: on the 118 tests of the synthetic set, with both rules, no
verdict and no warning moved. The largest changing area grew in two reversing tests, toward the
area they draw: `iso-changing-6-pairs` from 43.54% to 51.01% of the frame, which draws 50.9%,
and `reverse-1hz-20` from 19.17% to 19.27%, which draws 20.2%. On the 49 clips and time ranges
of the real footage no verdict moved, harmless or flashing. No verdict of the reference set
changes, so step 3 does not apply, and the stricter reading stands.

### Consequences

* Good, because a reversing pattern over 25% fails wherever it lies against the tiles, at the
  three frame sizes measured and with stripes 10 and 60 pixels wide.
* Good, because it needs no number and no neighbouring tile: the frame map already holds both
  distances of every pixel, and the test is two comparisons per flip.
* Good, because no drift slower than half a period a frame is touched, so the slow and the fast
  end of flow stay where ADR 0100 put them.
* Bad, because a reversal that moves an edge at the same time, a pattern that swaps light and
  dark and shifts by a pixel in the same frame, is judged by the distances alone again. Its
  tiles inside the stripes still see deep flips, and its end tiles are judged with the tile
  ahead of them
  ([ADR 0177](0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md)),
  but no test covers it.
* Neutral, because the distances are held up to 255 pixels. A pixel more than 255 pixels from
  both ends of its stripe keeps both distances in any frame, but in a drift a pixel flips only
  when an edge passes it, so it is next to an end of its stripe and never that far from both.

### Confirmation

`a_flip_that_keeps_both_ends_of_its_stripe_is_deep` in
`crates/seizurecheck-core/src/pattern/motion.rs` tests the rule on one pixel.
`crates/seizurecheck-core/tests/pattern/tile_edges.rs` tests the two cases of issue 92, reversing
patterns of 25.009% at unaligned positions in all four orientations, one whose first tile column
starts at ten positions across a tile, and a drift whose end tiles hold 2 lines of its stripes.
The four tests `every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_<n>`
hold the drift tests of the synthetic set.

## Pros and Cons of the Options

### A flip that keeps both ends of its stripe is deep

A flip counts as deep, as one in the middle of a stripe does, when the stripe it left and the
stripe it joined start and end at the same samples along the line.

* Good, because the measured loss of reversing patterns is 0 at every position, frame size and
  stripe width measured.
* Good, because it adds no number, and drifts and oscillations keep the classes they had.
* Bad, because it does nothing for an oscillation, whose edges move; ADR 0177 covers that.

### Judge each flowing tile with the tile ahead of it, and nothing per pixel

The rule of ADR 0177 alone: a flowing tile is changing when its flips and those of the next tile
along the scan line, on the side its stripes continue to, go against its direction more than a
quarter.

* Good, because one rule covers reversal and oscillation at the ends of a pattern.
* Bad, because it left up to 0.257% of a 640 x 360 frame of a reversing pattern at 45 degrees,
  and with stripes 60 pixels wide it still missed up to 25.8% of the pattern at 45 degrees,
  against 26.1% before.
* Bad, because inside coarse stripes the tile ahead of a tile at a stripe's start lies in the
  stripe's middle, where every flip is deep and none has a side, so the sum goes against
  nothing.

### A flowing tile takes the class of a changing tile ahead of it

A flowing tile is changing when the next tile along the scan line, on the side its stripes
continue to, is changing.

* Good, because it removes the loss of oscillating patterns at 1920 x 1080 too.
* Bad, because a drift's end tile on the side where its stripes leave the pattern is changing,
  since its flips have no side, and the tile behind it then turns changing too. The flowing area
  of a drift at one period a second fell by up to 2.7% of a 1920 x 1080 frame at 30 degrees,
  against 1.1% before, and by up to 9.5% of a 640 x 360 frame against 5.2%. No verdict of the
  measured drifts moved, but a drift became more changing because of the rule.

### A tile that cannot be sorted counts as changing

A tile whose flips are all on one side and none deep would count as changing, the stricter
reading where the tile alone cannot tell.

* Good, because it needs no neighbour.
* Bad, because the end tile of a drift on the side where its stripes enter sees exactly that:
  every flip back and none deep, as the unit test of the flip shows for one pixel. Every
  drifting pattern would gain changing tiles along that side, and coarse drifts, whose tiles
  inside a stripe see an edge sweep past with one-sided flips, would turn changing as a whole.
  Not built, for that reason.

## More Information

A pattern failure names this record as the interpretation
`a-flip-that-keeps-both-stripe-ends-is-deep`, whose lenient reading needs a second pattern check
([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)).

The measurements ran on the scratch harness of the change that added this record, against the
commit before it and the change itself, with the analysis of ITU-R BT.1702-3 alone, 30 frames
per case with the motion and 16 still. The changing area is the largest area of a changing
failure; every rectangle covered about half of the frame, so a changing pattern always failed
and reported its area.
