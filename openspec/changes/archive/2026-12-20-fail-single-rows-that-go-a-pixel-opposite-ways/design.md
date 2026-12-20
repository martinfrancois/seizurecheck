## Context

The frame map is built in several ways that must agree: from all four chain samples of a pixel
at once (`read_all`), from the compact samples of the fast scan (`interior_row`,
`interior_tile_16x16`, `count_compact_pixel`, `coherent_fine`, `tile_continued_from` and two
helpers in `scan.rs`), one direction after the other (`read_pixel`, ADR 0326), and by the
emitters that write the stripes of strong runs direction by direction (`write_map_pixel`).

## Goals / Non-Goals

**Goals:** single rows that go a pixel opposite ways fail at every timing; rows half a period
apart, whose column chains are finer than the band, stay out of the pattern; every way of
building the map gives the same map; no frame map grows.

**Non-Goals:** a pairing of the two diagonals like that of rows and columns; any change to the
coherence or checkerboard tests.

## Decisions

- `primary_of` settles the primary direction from four optional periods, and `compact_primary`
  and `compact_ranks` apply it to the compact samples.
- `read_pixel` marks a pixel `YIELDED` when it reads the columns. The bit said before that the
  pixel holds the period along rows; a held period of 0 says now that it holds none, as no chain
  has a period of 0. The diagonals read the bit.
- The emitters keep no state beside the map pixel. A diagonal whose shorter period lies inside
  the band asks the compact samples along rows and columns at that pixel whether one of them
  yielded, and only then.

## Risks / Trade-offs

- Stripes inside the band under a texture finer than the band along the other axis now count,
  the stricter reading.
- The emitters read two compact samples for a diagonal stripe pixel only where its period is
  shorter than that of the rows or columns that hold the place and lies inside the band.
