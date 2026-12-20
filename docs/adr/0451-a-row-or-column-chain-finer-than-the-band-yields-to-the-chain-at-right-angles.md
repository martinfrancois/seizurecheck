---
status: accepted
date: 2026-12-20
decision-makers: ["martinfrancois for the verdict, on 2026-12-01 in issue 312; implementing coding agent for the rule that gives it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A row or column chain finer than the band yields to the chain at right angles

## Context and Problem Statement

The frame map gives each pixel a primary direction: of the directions with a strong chain, the
one with the shortest period, the first of rows, columns and the two diagonals on a tie
([ADR 0326](0326-the-frame-map-is-built-one-direction-at-a-time.md)). The fine end of the band
is tested on that period, so a pixel whose shortest strong chain is finer than the band leaves
the pattern ([ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)).

Take upright stripes with a period of 20 pixels over 28.1% of a 1920 x 1080 frame, and let every
other row go a pixel one way and the rows between them a pixel the other way
([issue 312](https://github.com/martinfrancois/seizurecheck/issues/312)). Once the rows have
moved, the pixels between the two places of each edge alternate light and dark down the column.
That makes a chain along the column with a period of 2 pixels and 540 pairs, finer than the band,
which ends at 3.06 pixels at this size. It took the primary place from the chain of 20 pixels
along the row, so 4 of every 20 columns of the stripes left the pattern. The changing area fell
from 583,408 pixels to about 466,700, under the limit of 518,400, and single rows passed when they
took four frames for the pixel or jumped once at frame 30. Bands of 8 rows failed at the same
timings: their column chains have a period of 16 pixels, inside the band, and the rows keep the
place.

martinfrancois decided on 2026-12-01 that single rows that move opposite ways fail as bands of 8
rows do: where the texts give no row count, a possible hazard is caught.

Which chain gives such a pixel its primary direction, when the chain along one axis is finer than
the band and the one at right angles lies inside it?

## Decision Drivers

* Single rows that go a pixel opposite ways fail as bands of 8 rows do, by martinfrancois's
  decision of 2026-12-01.
* Stripes finer than the band still do not count, whatever direction measures them.
* Fine textures with no stripes inside the band stay out of the pattern, and the still stripes
  that ADR 0292 passes keep passing
  ([ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)).
* Every way the frame map is built gives the same map. One of them reads the directions one
  after the other and keeps 4 bytes per pixel beside the map, and the emitters keep only the map
  pixel ([ADR 0326](0326-the-frame-map-is-built-one-direction-at-a-time.md)). The rule must fit
  in what they keep.

## Considered Options

* The shortest strong period, as before
* Any chain inside the band before any chain finer than it
* Rows and columns settle between them, then the shortest period
* Rows and columns settle between them, and a diagonal inside the band yields with them
* Rows and columns settle between them, after the shortest period of all four

## Decision Outcome

Chosen option: "Rows and columns settle between them, and a diagonal inside the band yields with
them", because it is the only option that fails the single rows, keeps rows half a period apart
out of the pattern and fits in one bit per pixel for the frame map that reads one direction at a
time.

Where the chain along rows and the one along columns are both strong and only one of them lies
inside the band, the other yields. The chains along the diagonals then take the primary place
only when they are finer than the band, and with the shortest period among them. Everywhere
else the shortest period takes the place, the first direction on a tie, as before.

### Consequences

* Good, because single rows that go a pixel opposite ways fail at every timing under ITU-R,
  Ofcom, ISO and NHK/JBA, as bands of 8 rows do.
* Good, because a grating finer than the band still leaves the pattern. Seen along the axis at
  right angles to the one that measures it finer, it shifts by at least 0.33 of a period from one
  line to the next, so at most about a third of a tile's pixels agree with their neighbour
  across and the tile fails the coherence test. Along a diagonal it measures longer than along
  the axis that finds it finer than the band, so where that axis keeps the place the diagonal
  takes nothing, and where that axis yields the diagonal yields with it.
* Good, because the yielded chain still keeps the diagonals inside the band out, so a fine
  texture that only a diagonal reads inside the band, such as rows half a period apart, stays
  out of the pattern.
* Bad, because stripes inside the band under a texture finer than the band along the other
  axis now count where that texture hid them before, for example upright stripes under dark
  lines every other row. This is the stricter reading.
* Bad, because the frame map that reads one direction at a time keeps one more bit per pixel.
  It is the bit that said the pixel holds the period along rows, which now holds 0 for none.
  The emitters read the compact samples along rows and columns of a pixel when a diagonal inside
  the band would take the place from them.

### Confirmation

`oscillation::lines_that_go_a_pixel_opposite_ways_are_changing` fails all six cases, single rows
and bands of 8 rows at each timing, under the four rule sets.
`oscillation::single_rows_half_a_period_apart_that_go_a_pixel_together_are_not_seen` keeps rows
half a period apart out. In `crates/seizurecheck-core/src/pattern/frame_map.rs` the tests
`a_chain_along_rows_or_columns_finer_than_the_band_yields_to_the_one_at_right_angles`,
`the_compact_samples_settle_the_primary_place_as_the_chains_do`,
`a_diagonal_inside_the_band_does_not_take_the_place_from_rows_the_columns_yielded_to` and
`rows_that_alternate_along_the_columns_finer_than_the_band_stay_primary` pin the rule in each
way the map is built.

## Pros and Cons of the Options

### The shortest strong period, as before

The primary direction is the one with the shortest strong period, whatever band it lies in.

* Good, because it needs no state beyond the period of the primary direction.
* Bad, because single rows that go a pixel opposite ways lose a fifth of their stripes and pass
  at two of three timings, against martinfrancois's decision.

### Any chain inside the band before any chain finer than it

A chain finer than the band takes the primary place only where no direction has a strong chain
inside the band.

* Good, because it keeps the pixels between two places of an edge in the stripes along the row.
* Bad, because a grating finer than the band can measure inside it along a diagonal, 1.41 times
  longer. At 1920 x 1080 that holds for gratings of 2.16 to 3.06 pixels, and the coherence test
  of a fine diagonal looks at the next pixel on the same row or column
  ([ADR 0247](0247-check-coherence-on-adjacent-diagonal-lines.md)), which agrees. Stripes finer
  than the band would count.

### Rows and columns settle between them, then the shortest period

Where one of rows and columns is finer than the band and the other lies inside it, the one
inside takes the place; the diagonals then take it with any shorter period.

* Good, because single rows fail at every timing.
* Bad, because rows half a period apart, which go a pixel together, turned into a pattern. Their
  columns alternate every row, a period of 2 pixels, and yield to the rows. Along a diagonal the
  same alternation reads as about 3.1 pixels, just inside the band, and took the place from the
  rows of 20 pixels. Its coherence test found the next pixel on the row agreeing, and 582,805
  changing pixels failed a picture whose stripes all lie finer than the band. The rule as before
  found no pattern in it.

### Rows and columns settle between them, and a diagonal inside the band yields with them

The chosen rule, as described above.

* Good, because it fails single rows and keeps rows half a period apart out.
* Good, because one bit per pixel carries it from the columns to the diagonals.
* Neutral, because where a diagonal finer than the band is longer than the chain that yielded,
  the pixel leaves the pattern, as it did before.

### Rows and columns settle between them, after the shortest period of all four

The shortest strong period of all four directions is found first. Only where it is along rows or
columns, finer than the band, and the chain at right angles lies inside the band, does that chain
take the place.

* Good, because it changes the map only where a row or column chain finer than the band was the
  shortest.
* Bad, because the diagonals must compare with the period of the chain that yielded, while the
  map pixel holds the period of the one that took the place. The frame map that reads one
  direction at a time keeps no room for another 20-bit period between the columns and the
  diagonals, and the emitters keep only the map pixel.

## More Information

Measured on the drawn frames of `oscillation.rs` under ITU-R BT.1702-3, largest changing area in
pixels, before this change at 547f51b5 and with it:

| Rows per band | Movement | Before | With this rule |
| --- | --- | --- | --- |
| 8 | a jump every 15 frames | 582,787 | 582,787 |
| 8 | a pixel over four frames, every 15 frames | 583,263 | 583,263 |
| 8 | one jump, at frame 30 | 578,892 | 578,892 |
| 1 | a jump every 15 frames | 583,138 | 583,262 |
| 1 | a pixel over four frames, every 15 frames | 0 | 583,378 |
| 1 | one jump, at frame 30 | 0 | 583,231 |
| 1, half a period apart, together | a jump every 15 frames | 0 | 0 |

The limit is 518,400. Before, single rows had about 466,600 to 466,800 pixels of pattern while
they lay apart, and the 583,138 of single rows jumping every 15 frames came from the one frame
at which they lay aligned again. With rows and columns settled first and the diagonals taking the
place with any shorter period, rows half a period apart had 582,805.

[ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)
recorded the passes of single rows as they were and linked issue 312.
