---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A tile at the edge of a pattern counts toward the pattern next to it

## Context and Problem Statement

The frame map tests coherence per square tile, 16 pixels at 1920 x 1080: a tile is kept when at
least 7/10 of its pixels with a strong chain have a neighbour on the next line across the stripe
with a strong chain of the same polarity
([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). The last line of a
pattern has no stripe beyond it. A tile that holds only the last one, two or three lines of a
pattern therefore has 0/1, 1/2 or 2/3 of its pixels agreeing and is dropped, and its pixels do
not count toward the pattern's area
([ADR 0099](0099-pattern-area-is-the-pixels-of-one-connected-pattern.md)). Every pixel in such a
tile continues the pattern; the tile fails only because the pattern ends inside it.

[Issue 90](https://github.com/martinfrancois/seizurecheck/issues/90) found it with upright stripes
over `rect(100, 100, 650, 798)` at 1920 x 1080, reversing every 8 frames: 25.01% of the frame,
over the 25% limit for a changing pattern, and a pass under all four rule sets with a pattern
rule. The tile row from row 896 holds rows 896 and 897 and is dropped, and the 1,300 pixels it
loses take the area to 24.95%. A pass where the texts demand a fail is the side the tool must not
err on.

How much area is lost, and how should a tile that a pattern only partly covers count?

## Decision Drivers

* A pattern whose area is over a limit fails wherever it lies against the tiles, and one at or
  under a limit does not fail because of the fix.
* The texts limit the area a pattern occupies (Ofcom Annex 1, paragraph 5.1; ITU-R BT.1702-3,
  Attachment 1 to Annex 1; ISO 9241-391, 5.3.1), and ADR 0099 counts a pattern's pixels. A pixel
  that continues a pattern is part of the area it occupies, so the reading of "area" is not
  open; only the coherence test's edge effect is.
* The coherence test exists to keep noise out. Every negative of the synthetic set and every
  harmless clip of the reference footage must keep passing
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md), step 3).
* Integer counts per tile, combined in a fixed order, so that the result is the same on every
  platform and for every number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md),
  [ADR 0126](0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md)).

## Considered Options

* Keep the tile test and place threshold tests on tile edges
* An edge tile counts toward the one pattern next to it
* An edge tile counts toward the first neighbour it passes with
* An edge tile must pass the coherence test looking back
* An edge tile becomes a pattern tile
* An edge tile joins every pattern it continues
* A pixel agrees when either neighbour across agrees
* The last line of a pattern agrees with the line before it
* A coherence window centred on each pixel
* Smaller tiles

## Decision Outcome

Chosen option: "An edge tile counts toward the one pattern next to it", because it is the only
option measured that removes the loss at 1920 x 1080 and 3840 x 2160 in every orientation
without moving a verdict of the synthetic set; every option that let a rescued tile join
patterns joined noise into a failure.

The rule. A tile that fails the coherence test, is not two-directional, and passes the coherence
test as one block with a neighbour is an edge tile. The neighbour must have passed both tile
tests and hold pattern pixels in the band. Of the neighbours that qualify, the edge tile belongs
to the one that most of its pixels continue: a pixel continues a tile when its neighbour across
the stripe on the line before agrees with it and lies in that tile. On a tie, and when no pixel
continues any of them, the first in a fixed order wins: the four neighbours that share a side,
then the four that share a corner. An edge tile keeps its pixels.
They count toward the pattern of that one neighbour, take part in the time on screen and the
motion of their own tile like any pattern pixel, and are no longer counted as dropped by the
coherence test. An edge tile joins no other tile into the pattern, so it never connects two
patterns, and which tiles form a pattern is what it was.

The block test adds the tile's two coherence counts to the neighbour's. A tile with `k` lines of
clean stripes beside a full tile of 16 has `16 (16 + k - 1)` of `16 (16 + k)` pixels agreeing,
94% or more, so every edge tile of a pattern with straight edges passes. The corner tile of a
pattern whose last lines run along two of its sides, as diagonal stripes have, finds a full
tile across its corner. The block test passes with a pattern that merely lies beside the edge
tile as well, which is why the owner is the tile its lines continue.

Measured worst case, before and after, for still stripes with a period of 20 pixels scaled with
the frame, on black, in a rectangle of about 75% by 67% of the frame. Each side was moved across
every offset against the tile grid, the left and top together and the right and bottom together,
and the two worst losses are added. The loss is the area of the run without the coherence test
less the area found; on clean stripes on black the coherence test drops nothing else.

| Frame, tile | Upright | Level | 45 degrees | 30 degrees | 22.5 degrees | 30 degrees, period of 5 pixels scaled |
| --- | --- | --- | --- | --- | --- | --- |
| 640 x 360, 8 pixels, before | 0.626% | 0.314% | 1.293% | 1.783% | 1.652% | not compared |
| 640 x 360, after | 0 | 0 | 0.211% | 0.286% | 0.174% | not compared |
| 1920 x 1080, 16 pixels, before | 0.207% | 0.103% | 0.210% | 0.205% | 0.199% | 0.567% |
| 1920 x 1080, after | 0 | 0 | 0 | 0 | 0 | 0 |
| 3840 x 2160, 32 pixels, before | 0.103% | 0.051% | 0.098% | 0.092% | 0.085% | 0.230% |
| 3840 x 2160, after | 0 | 0 | 0 | 0 | 0 | 0 |

For upright and level stripes the loss is at most 3 lines along the far side across the stripes:
over a pattern as wide as the frame that is 3 x 1,920 = 5,760 pixels, 0.278% of 1920 x 1080. The
near side never loses, because its lines agree with the lines after them. Diagonal stripes lose
on two sides, slanted ones with a short period more, because some pixels in every tile have a
neighbour across a stripe boundary and an edge tile then needs more lines to pass.

The stationary limit loses the same pixels as the changing one, since both count the same
pattern pixels. The pair count does not move: the lines a tile drops repeat the chains of the
lines that stay, so the largest pair count of a pattern is lost only with the whole pattern.
The time on screen does not move for a pattern that stays in place: a dropped pixel never
becomes a pattern pixel, and a kept one has the same first frame as before.

Deciding steps. No text or tool describes coherence or tiles (steps 1a to 1d). The options were
measured on the 118 tests of the synthetic set and on the edge positions above (step 2), and the
chosen option is the strictest of those that keep every negative passing (step 3):

| Option | Verdicts of the synthetic set that change | Largest pattern of the noise negatives |
| --- | --- | --- |
| tile test as it was | none | `noise-cell-16` 8.35%, `noise-grey-cell-12` 7.13%, `noise-cell-8` 2.24% |
| an edge tile counts toward the one pattern next to it | none | `noise-cell-16` 9.71%, `noise-grey-cell-12` 8.69%, `noise-cell-8` 2.75% |
| an edge tile counts toward the first neighbour it passes with | none | `noise-cell-16` 9.70%, `noise-grey-cell-12` 8.69%, `noise-cell-8` 2.75% |
| an edge tile must pass the coherence test looking back | none | `noise-cell-16` 8.48%, `noise-grey-cell-12` 7.59%, `noise-cell-8` 2.29% |
| an edge tile becomes a pattern tile, neighbours sharing a side or a corner | `noise-grey-cell-12` fails | `noise-grey-cell-12` 55.12%, `noise-cell-16` 38.18%, `noise-cell-8` 37.68% |
| an edge tile becomes a pattern tile, neighbours sharing a side | `noise-grey-cell-12` fails | `noise-grey-cell-12` 52.01%, `noise-cell-16` 36.86%, `noise-cell-8` 34.44% |
| an edge tile joins every pattern it continues | `noise-grey-cell-12` fails | `noise-grey-cell-12` 54.38%, `noise-cell-16` 37.75%, `noise-cell-8` 35.63% |
| a pixel agrees when either neighbour across agrees | `checker-3`, `noise-cell-8`, `noise-grey-cell-12`, `noise-live-cell-4` fail | `noise-grey-cell-12` 58.37%, `noise-cell-8` 40.33% |
| the last line agrees with the line before it | `checker-3`, `noise-grey-cell-12` fail | `noise-grey-cell-12` 58.11%, `noise-cell-8` 39.82% |

The numbers are the largest pattern under the ITU-R detector, stationary and changing tiles
together. The noise grows under the chosen option because tiles next to the noise that passed
the coherence test now count. The positives grow by up to 0.8 points, the most in
`dots-rows-12-by-30`, 98.59% to 99.37%.

One test of the motion rule moved. 60 spokes turning at one period per second
([ADR 0117](0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md)) were
37.28% changing and 57.78% changing or stationary, and are now 36.77% and 57.96%, and still fail
both limits. Tiles at the border of the coherent spokes were dropped in some frames and kept in
others, so their pixels came back after an absence, which the motion rule counts as flashing. As
edge tiles they keep their pixels in those frames, and some tiles that were changing are
flowing or stationary.

The real footage of the reference set, 24 harmless clips and 5 flashing files in 49 parts,
gives the same verdicts as before under every rule set.

What is left (step 4). At 640 x 360, with tiles of 8 pixels, slanted stripes still lose up to
0.286% of the frame: a tile that passed the tile tests on its own at the corner of such a
pattern is a pattern of its own, because the edge tiles between it and the rest join nothing.
Letting them join is the option that joins noise. Reversing patterns lose area at a second place
that this record does not touch: a tile at the start or the end of the scan lines that holds
only the pixels nearest one end of their stripes is sorted as flowing
([issue 92](https://github.com/martinfrancois/seizurecheck/issues/92)).

### Consequences

* Good, because a pattern over a limit with straight edges fails at every position against the
  tile grid at 1920 x 1080 and 3840 x 2160, and upright and level ones at every frame size
  measured.
* Good, because which tiles form a pattern does not change, so splitting by objects in front
  ([ADR 0099](0099-pattern-area-is-the-pixels-of-one-connected-pattern.md)) and the two
  patterns of `two-patterns-22-each` and `occluder-64` stay as they were.
* Good, because the threshold tests no longer need to put a pattern's edge on a tile edge.
* Bad, because the noise negatives and other textures count up to about 1.6 points more of the
  frame, which takes them closer to the limits.
* Bad, because a corner tile that holds the last lines of two patterns, one ending from above
  and one from the left, belongs to one of them only. Each continues about one line into it, and
  the fixed order gives it to the left one, so the other loses a few dozen pixels at most.
* Bad, because a tile of partly coherent texture beside a pattern can pass the block test and
  count toward that pattern. A pattern on such a texture counts more than its own pixels. Binary
  and grey noise in cells of 3 to 16 pixels around reversing stripes of 24.9% of the frame made
  the stripes fail before this change too, because noise tiles that pass the coherence test join
  them by side.
* Bad, because the measured area now depends on a block test of two tiles, a second number
  next to the coherence share of 7/10 that no source gives.
* Bad, because the frame map looks at one more chain sample per pixel, for the line before,
  and makes a second pass over the tiles of a frame, about 8,000 at 1920 x 1080. In
  `cargo xtask benchmark` against the commit before, on a machine under other load, the pattern
  check on one thread took 5% longer on uniform grey and on stripes with a period of 20 pixels
  and 7% longer on binary noise. On the figures of `docs/performance.md`, 28.0, 68.6 and
  131.3 ms, that is still under the design's targets of 30, 100 and 165 ms.

### Confirmation

`crates/seizurecheck-core/tests/pattern/tile_edges.rs` tests the pattern of issue 90; still
patterns of 40.011% and 39.996% at unaligned positions and at the limit on tile edges, upright,
level and at 45 and 30 degrees; changing ones of 25.009% unaligned in upright and level
stripes, of 24.992% unaligned and at the limit on tile edges in all four orientations; and a
changing pattern whose bottom moves across a whole tile.
`an_edge_belongs_to_the_tile_its_lines_continue_not_to_the_first_beside_it` in
`crates/seizurecheck-core/src/pattern/frame_map.rs` tests the owner. The frame-rate tests in
`frame_rates.rs` end their pattern 2 rows after a tile edge. `a_tile_that_holds_the_last_two_lines_of_a_pattern_is_its_edge`
in `crates/seizurecheck-core/src/pattern/frame_map.rs` and
`an_edge_tile_counts_toward_the_one_pattern_it_is_the_edge_of` in `area.rs` test the rule, and
the four tests `every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_<n>`
the negatives.

## Pros and Cons of the Options

### Keep the tile test and place threshold tests on tile edges

The frame-rate tests of the pattern limits put their rectangle on tile edges and say why.

* Good, because nothing changes.
* Bad, because a pattern over a limit passes when its far edge leaves a few lines in the last
  tile, up to 0.278% of the frame at 1920 x 1080 for upright stripes and 0.567% for fine slanted
  ones.

### An edge tile counts toward the one pattern next to it

The rule of the decision outcome.

* Good, because it removes the loss at 1920 x 1080 and 3840 x 2160 and keeps every verdict of
  the synthetic set.
* Good, because the tile tests and the tiles that form a pattern stay as they were.
* Bad, because a corner tile that is a pattern of its own stays apart, which leaves a small loss
  for slanted stripes at tiles of 8 pixels.

### An edge tile counts toward the first neighbour it passes with

The rule of the decision outcome, with the owner taken as the first neighbour in the fixed order
that qualifies.

* Good, because it removes the same loss and needs no count of where pixels continue.
* Bad, because a pattern that shares a side with the edge tile takes it from the pattern whose
  lines it holds. The tile at the end of a pattern's last tile row, beside another pattern, goes
  to that one, and the pattern it continues loses up to 3 lines of a tile, 48 pixels at
  1920 x 1080.

### An edge tile must pass the coherence test looking back

A tile that fails the coherence test would be an edge tile only when 7/10 of its strong pixels
have an agreeing neighbour on the line before, so that a tile of partly coherent texture beside
a pattern does not count.

* Good, because the noise grows less: `noise-cell-16` 8.48% against 9.71%.
* Bad, because slanted stripes lose again at 1920 x 1080, up to 0.310% of the frame for the fine
  stripes at 30 degrees: a tile with one or two lines of them has too few pixels whose line
  before agrees.

### An edge tile becomes a pattern tile

A tile that passes the block test with a neighbour is kept like any tile that passed, and joins
the pattern tiles that share a side with it.

* Good, because it removes every loss measured on slanted stripes at 640 x 360 as well.
* Bad, because a tile next to two separate patches of noise that passed joins them: grey noise
  in cells of 12 pixels fails with 55.1% of the frame in one pattern.

### An edge tile joins every pattern it continues

An edge tile joins each neighbour it passes the block test with, and no other tile.

* Good, because the corner tile of a slanted pattern joins the rest: 0.043% lost at 640 x 360.
* Bad, because an edge tile between two patches of noise still joins them: grey noise in cells
  of 12 pixels fails with 54.4%.

### A pixel agrees when either neighbour across agrees

The coherence test would count a pixel when the line before or the line after it continues its
stripe, so that the last line of a pattern agrees with the line before it.

* Good, because every line of a clean pattern agrees, at the edges too.
* Bad, because noise agrees far more often: four negatives fail, and the share of 7/10 would
  have to be measured again from scratch.

### The last line of a pattern agrees with the line before it

A pixel whose next line has no strong chain in its direction would count as agreeing when its
line before agrees, so only the end of a pattern is treated differently.

* Good, because it changes the test only where a pattern ends.
* Bad, because cell noise ends a small pattern at every cell boundary: two negatives fail.

### A coherence window centred on each pixel

Each pixel would be tested on the tile-sized window around it, so the last line of a pattern
sits in a window half filled with the pattern.

* Good, because a window around an edge pixel holds about 8 lines of the pattern.
* Bad, because the window's share falls below 7/10 again where the stripes' own share is under
  about 0.79, as for fine slanted stripes, and it costs a box sum per pixel and frame.
* Neutral, because this option was not built: the chosen option met the drivers first.

### Smaller tiles

Tiles of 8 pixels at 1920 x 1080, which ADR 0099 measured as keeping every negative passing.

* Good, because a lost line is a smaller share of a smaller tile row.
* Bad, because the loss is in lines, not tiles: still up to 3 lines along a side. At 640 x 360,
  whose tiles are 8 pixels, upright stripes lost 0.626% of the frame.

## More Information

Measured with a test of the pattern analysis in a scratch copy of the code, at `main` of
2026-11-15 (commit 70efc38), 3 frames at 4 frames per second so that a still pattern is on
screen for 0.5 s, the ITU-R BT.1702-3 rule set alone. The reference run switched the coherence
test off. The periods were 7, 20 and 40 pixels at the three sizes, and the fine slanted stripes 5
and 10 pixels at 1920 x 1080 and 3840 x 2160. At 640 x 360 the fine stripes were drawn with
another period in the reference run than in the others, so they are not compared. The synthetic
set ran in full under the four rule sets with a pattern rule, and its expected verdicts and
warnings were checked by its own test.

The block test should be measured again with the coherence share when the reference set holds
real footage of fences, blinds, brick and striped cloth over a large part of the frame.
