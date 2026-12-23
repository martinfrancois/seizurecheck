---
status: accepted
date: 2026-12-23
decision-makers: ["martinfrancois for the verdict, on 2026-12-01 in issue 312; implementing coding agent for the rule that gives it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pixels between shifted rows stay in their stripes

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
timings: their column chains have a period of 16 pixels, inside the band, so those pixels still
count, through the columns.

martinfrancois decided on 2026-12-01 that single rows that move opposite ways fail as bands of 8
rows do: where the texts give no row count, a possible hazard is caught.

## Decision Drivers

* Single rows that go a pixel opposite ways fail as bands of 8 rows do, by martinfrancois's
  decision of 2026-12-01.
* Stripes finer than the band still do not count, whatever direction measures them, and neither
  do fine textures such as dots, whose rows happen to repeat inside the band.
* The still stripes that ADR 0292 passes keep passing
  ([ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)).
* Every way the frame map is built gives the same map, and the tests that keep or drop a tile
  read one tile and its border only, so that a frame that repeats most tiles stays cheap
  ([ADR 0326](0326-the-frame-map-is-built-one-direction-at-a-time.md)).

## Considered Options

* The shortest strong period, as before
* Any chain inside the band before any chain finer than it
* The finer of rows and columns yields the primary place to the one inside the band
* Masked pixels return to every tile that the tile tests keep
* Masked pixels return to a kept tile that shows the light and the dark stripes without them

## Decision Outcome

Chosen option: "Masked pixels return to a kept tile that shows the light and the dark stripes
without them", because it is the only option that fails the single rows and leaves dots,
rows half a period apart and slanted gratings finer than the band as they were.

A masked pixel has a strong chain along rows and one along columns, one of them inside the band
and the other finer than it. The primary direction, the tile tests and the areas they drop stay as
they were. Take a tile that those tests keep and that holds a pattern pixel without the masked ones.
In it, the masked pixels whose chain inside the band runs one way return to the pattern with that
chain's stripe and pairs when, for the light stripes and for the dark ones apart, at least a quarter
of the stripe's pixels stay in the pattern along that way without them. The pixels are counted over
the tile and the tile on each side of it along the chain, whether the tile tests keep those two or
not:

```text
4 * alone >= alone + masked        for light and for dark
```

The quarter lies between two cases. Stripes 3 pixels wide whose single rows lie 2 pixels apart
keep a third of their pixels. Dots half a pitch apart keep no pixel of a dot, as each one is
masked.

The tiles beside take part because a tile can lie inside one stripe. It then holds the other kind
only as masked pixels, and by itself it would lose them all. Stripes with a period of 32 pixels that
start at a tile's edge at 1920 x 1080 are such a case.

### Consequences

* Good, because single rows that go a pixel opposite ways fail at every timing under ITU-R,
  Ofcom, ISO and NHK/JBA, as bands of 8 rows do.
* Good, because the rule only adds pixels, and only to a tile that already is a pattern. A tile
  that the coherence test or the checkerboard test drops stays out, so rows half a period apart
  and slanted gratings finer than the band keep the reading they had.
* Good, because the rule reads samples that every builder of the map has, and three tiles at most.
* Bad, because a tile's map now depends on the tiles beside it. A map copied from another rule set
  compares the masked pixels of each copied tile once more.
* Bad, because light or dark stripes of 2 pixels or less, whose single rows no longer overlap
  once they lie 2 pixels apart, have no pixel left to show the stripe. Their masked pixels stay
  out, as before.
* Bad, because the rule covers rows and columns only. In slanted stripes that the scan measures
  along a diagonal, pixels that alternate along the row or the column still leave the pattern.
* Bad, because stripes inside the band under a texture that alternates every line along the other
  axis now count where a quarter of each stripe is free of it. This is the stricter reading.

### Confirmation

In `crates/seizurecheck-core/tests/pattern/oscillation.rs`:

* `lines_that_go_a_pixel_opposite_ways_are_changing` fails single rows and bands of 8 rows at
  each timing, and stripes as wide as a tile, under the four rule sets.
* `single_rows_and_columns_of_thin_stripes_that_go_a_pixel_opposite_ways_are_changing` fails
  stripes 4 and 3 pixels wide, upright and level, after one late jump.
* `dots_half_a_pitch_apart_that_jump_are_not_seen`,
  `single_rows_half_a_period_apart_that_go_a_pixel_together_are_not_seen` and
  `a_slanted_grating_finer_than_the_band_that_jumps_is_not_seen` pass, as before the change.

In `crates/seizurecheck-core/src/pattern/frame_map.rs`,
`wave221b_recorded_strong_runs_emit_matches_legacy_bit_exact` compares every way the map is built
on frames whose masked pixels return and on frames whose masked pixels stay out.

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

### The finer of rows and columns yields the primary place to the one inside the band

Where one of rows and columns is finer than the band, under 3 pixels, and the other lies inside
it, the one inside takes the place before the tile tests run, and a diagonal inside the band
yields too. An earlier draft of this change did this.

* Good, because single rows fail at every timing, and rows half a period apart and slanted
  gratings stay out.
* Bad, because dots turned into a pattern. Every pixel of a dot between two dots of the next row
  yielded to the rows, so rows of dots with a pitch of 8 or 10 pixels half a pitch apart, on a
  960 x 540 video shown at 480 x 270 CSS pixels, failed when they jumped, with 171,521 changing
  pixels. Before the change they passed.
* Bad, because every way of building the map had to settle the place anew, with a bit per pixel
  between the columns and the diagonals.

### Masked pixels return to every tile that the tile tests keep

The chosen rule without the test for light and dark.

* Good, because it fails the single rows and leaves the tile tests as they were.
* Bad, because the ground between dots alone passes the tile tests, about three quarters of the
  area. The masked pixels of the dots bring the rest back, and the dots fail as above. The slanted
  grating finer than the band and one case of rows half a period apart fail too.

### Masked pixels return to a kept tile that shows the light and the dark stripes without them

The chosen rule, as described above.

* Good, because dots keep the area they had: no light pixel stays without the masked ones, so
  none return.
* Neutral, because the quarter is a choice between a third, which stripes 3 pixels wide keep, and
  none, which dots keep. No standard gives a number for it.

## More Information

Measured on the drawn frames of `oscillation.rs` under ITU-R BT.1702-3, largest changing area in
pixels, before this change and with it. The limit is 518,400.

| One pixel each way, with a period of 20 pixels unless said | Before | Now |
| --- | ---: | ---: |
| Bands of 8 rows, one step at frame 15 | 582,787 | 582,787 |
| Bands of 8 rows, four steps from frame 15 | 583,263 | 583,263 |
| Bands of 8 rows, one step at frame 30 | 578,892 | 578,892 |
| Single rows, one step at frame 15 | 583,138 | 583,262 |
| Single rows, four steps from frame 15 | 0 | 583,378 |
| Single rows, one step at frame 30 | 0 | 583,231 |
| Bands of 8 rows, period of 32, four steps from frame 15 | 587,882 | 587,882 |
| Bands of 8 rows, period of 32, one step at frame 30 | 582,656 | 582,656 |
| Single rows, period of 32, one step at frame 15 | 586,880 | 587,520 |
| Single rows, period of 32, four steps from frame 15 | 0 | 587,991 |
| Single rows, period of 32, one step at frame 30 | 0 | 587,520 |

An area of 0 means that no span of changing stripes reached the limit. The dots, the rows half a
period apart and the slanted grating of the tests named above measured 0 before and measure 0 now.
When the masked pixels returned to every kept tile, the dots 8 pixels apart measured 171,521 pixels
and the slanted grating 172,800, each over the limit on its video, and the rows half a period
apart measured 582,104 pixels when they moved in four steps from frame 15.

[ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)
recorded the passes of single rows as they were and linked issue 312.
