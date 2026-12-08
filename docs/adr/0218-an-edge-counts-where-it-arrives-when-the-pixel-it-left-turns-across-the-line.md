---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An edge counts where it arrives when the pixel it left turns across the line

## Context and Problem Statement

[ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) reads the moves
of edges: a pixel at an end of its stripe that keeps its polarity and its primary direction
counts the edge there when the edge moves away from it. A tile is changing when the edges of its
neighbourhood, or of the tile alone, agree on one way and later on the other.

[Issue 158](https://github.com/martinfrancois/seizurecheck/issues/158): upright stripes with a period
of 120 pixels over 30.6% of a 1920 x 1080 frame, cut into level bands of 24 or 48 rows, every
other band jumping a pixel forward while the bands between jump a pixel back, and all returning
half a second later, were not changing, and passed. The issue put it down to edges that cancel
inside a neighbourhood, and noted that the scan reported half of the edge moves.

The cause is another. While the bands are apart, the two pixels between the edges of two
neighbouring bands are light in one band and dark in the other, so down a column they form
level stripes two bands high: a period of 48 or 96 rows, in the band at 1920 x 1080. Those
pixels are found along the columns then, and along the rows while the bands are aligned. When
the bands move apart, the pixel each edge leaves is one of them: it turns from the rows to the
columns and no longer counts the move. Only the move back, when the bands align again, is
counted, so no tile sees a turn. With bands of 8 rows the flips decide; with bands of 540 rows
the strip between the edges is too coarse to count.

How should the motion stage count a move whose pixel left behind turns to another direction?

## Decision Drivers

* No changing pattern between 25% and 40% of the frame may pass that fails today: the attack
  scenes of ADR 0167 and the scenes of
  [issue 130](https://github.com/martinfrancois/seizurecheck/issues/130),
  [issue 132](https://github.com/martinfrancois/seizurecheck/issues/132),
  [issue 137](https://github.com/martinfrancois/seizurecheck/issues/137),
  [issue 138](https://github.com/martinfrancois/seizurecheck/issues/138),
  [issue 139](https://github.com/martinfrancois/seizurecheck/issues/139) and
  [issue 144](https://github.com/martinfrancois/seizurecheck/issues/144).
* Still patterns stay stationary: the 250 encoded still patterns of
  [ADR 0207](0207-an-edge-lies-at-the-middle-between-its-two-stripes.md) and the 72 drawn ones
  under noise.
* Each move of an edge counts once, so that the test of agreement, more than three standard
  deviations of edges that move either way by chance, keeps its meaning.
* No new number.

## Considered Options

* Count the move where it arrives when the pixel it left turns across the line
* Count the move where it arrives whenever the pixel it left cannot count it
* Count every move both where it leaves and where it arrives

## Decision Outcome

Chosen option: "Count the move where it arrives when the pixel it left turns across the line",
because it makes all 16 scenes of the issue fail and moves no encoded still and no drawn still,
where counting at the arrival whenever the pixel left cannot count made 2 encoded stills fail
as changing.

The rule. A pixel that keeps its polarity and its primary direction, and whose stripe started
`k` samples before it in the frame before and starts at it now, counts the edge before it as
moved forward when the pixel `k + 1` samples back along the line, the one the edge left, is a
pattern pixel in both frames, found along the line's direction before and along the direction at
right angles to it now: columns across rows, the one diagonal across the other. The same holds at
the end of the stripe, for an edge that moved back. Where the pixel the edge left counts the
move itself, it does, and the pixel the edge arrived at does not, so a move counts once.

Why at right angles. Where parts of a pattern jump opposite ways, the strip between their edges
is light in one part and dark in the other, so it forms stripes along the edges, at right angles
to the line the stripes were found along. A pixel left behind that drops out of the pattern, or
turns to a diagonal, is what compression does at a still edge: at an I-frame of an MPEG-2 video
at 3 Mb/s the pixels at the edges of still stripes come and go, and counting their neighbours'
arrivals made a still pattern of level stripes under noise and one of stripes at 45 degrees
change for 0.1 s and fail.

### Consequences

* Good, because coarse stripes in bands that jump opposite ways are changing over the whole
  pattern, at every band height and cycle of the issue.
* Good, because a move still counts once, so the agreement test of ADR 0167 and every pattern
  whose pixels keep their direction count as before.
* Neutral, because parts that jump opposite ways along a diagonal form their strip along the
  other diagonal, and the rule covers them the same way, but no scene measured them.

### Confirmation

`an_edge_counts_where_it_arrives_when_the_pixel_it_left_is_found_across_the_line` in
`crates/seizurecheck-core/src/pattern/motion.rs` and
`coarse_stripes_in_bands_that_jump_opposite_ways_over_a_quarter_fail` in
`crates/seizurecheck-core/tests/pattern/oscillation.rs`. `turned_across` in `motion.rs` points here.

## Pros and Cons of the Options

### Count the move where it arrives when the pixel it left turns across the line

The arrival counts only when the pixel left behind is a pattern pixel in both frames and its
primary direction turned from the line's to the one at right angles.

* Good, because it closes the issue and moves no still pattern.
* Bad, because a pixel left behind that turns to another direction for another reason, or drops
  out of the pattern, still loses its move.

### Count the move where it arrives whenever the pixel it left cannot count it

The arrival counts when the pixel left behind lies in the frame and does not keep its polarity
along the line's direction.

* Good, because it closes the issue too.
* Bad, because the pixels at the edges of compressed still stripes drop out and turn often
  enough that their neighbours' arrivals agree on a way: 2 more of the 250 encoded stills
  failed, a still pattern of level stripes with a period of 20 pixels under noise of 16 code
  values and one at 45 degrees without noise, both MPEG-2 at 3 Mb/s, each for 0.1 s at an
  I-frame.

### Count every move both where it leaves and where it arrives

Every pixel that an edge arrives at counts the move, whatever the pixel the edge left counts.

* Good, because no move goes uncounted where either pixel can tell it.
* Bad, because each move then counts twice where both pixels tell it, and the two counts are not
  independent, so the test of agreement passes on fewer moves than it means to: twice the
  difference against twice the sum lowers the bar from three standard deviations to about 2.1.
