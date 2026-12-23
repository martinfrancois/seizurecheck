## Context

The frame map is built in several ways that must agree: from all four chain samples of a pixel
at once (`read_all`), one direction after the other (`build_with_scratch`, ADR 0326), as presence
bits from the compact samples (`compact_presence`), and by the two emitters that write the
stripes of strong runs direction by direction.

## Goals / Non-Goals

**Goals:** single rows that go a pixel opposite ways fail at every timing; dots, rows half a
period apart and gratings finer than the band at a slant keep their reading; every way of
building the map gives the same map; the tile tests stay as they are.

**Non-Goals:** a rule for the two diagonals like that of rows and columns; any change to the
primary direction, the coherence test or the checkerboard test.

## Decisions

- The rule adds pixels after the tile tests. `masked_count` holds the share of a quarter, per
  direction and for light and dark apart. It counts over a tile and the tile on each side of it
  along the chain, because a tile can lie inside one stripe. The roles of those two do not matter,
  so the answer rests on the samples alone, which every builder has.
- `build_with_scratch` and `read_all` collect the masked pixels in a list while the rows and the
  columns are at hand, and `retain_masked_that_count` leaves those that count. Frames without such
  pixels keep an empty list.
- The emitters keep only the map pixel, so `take_masked_rows` reads the rows' stripe before the
  columns are written and `take_masked_columns` the columns' stripe before the diagonals are.
- A stage that copies the map of the first stage of its group finds the tiles whose stripes differ.
  A tile can have the same stripes and other tiles beside it, so
  `add_tiles_whose_masked_pixels_differ` compares its masked pixels with the copied map.
- `compact_presence` asks only the tiles in which some strong pixel is too fine.

## Risks / Trade-offs

- Stripes inside the band under a texture that alternates every line along the other axis now
  count where a quarter of each stripe is free of it, the stricter reading.
- Light or dark stripes of 2 pixels or less keep the reading from before.
